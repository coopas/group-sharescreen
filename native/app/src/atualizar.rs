//! Mantém o app na última versão: procura sozinho, baixa fora de chamada e troca quando o app fecha ou quando a
//! pessoa toca em "Atualizar agora".

use crate::janela::Janela;
use gpui::{AppContext, AsyncApp, Context, WeakEntity};
use motor::atualiza::{self, Depois, Jeito, Nova};
use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard},
    time::Duration,
};

const PRIMEIRA: Duration = Duration::from_secs(6);
const DE_NOVO: Duration = Duration::from_secs(4 * 3600);
/// De quanto em quanto tempo olha se a chamada acabou.
const ESPERA: Duration = Duration::from_secs(60);

/// O que a janela mostra.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Versao {
    #[default]
    Atual,
    Procurando,
    Baixando(String),
    /// Baixada e conferida: entra quando o app fechar.
    Pronta(String),
    /// Existe, mas quem troca é a pessoa: nem pelo botão deu certo.
    AMao(String),
    Falhou,
}

struct Pronta {
    jeito: Jeito,
    versao: String,
    arquivo: PathBuf,
    depois: Depois,
}

/// Fica fora da janela porque é usada depois que ela fecha.
static PRONTA: Mutex<Option<Pronta>> = Mutex::new(None);

fn pronta() -> MutexGuard<'static, Option<Pronta>> {
    PRONTA.lock().unwrap_or_else(|e| e.into_inner())
}

fn pasta() -> PathBuf {
    crate::guardado::cache().join("atualizacao")
}

/// Chame por último, com a sala já avisada da saída.
pub fn ao_fechar() {
    let Some(p) = pronta().take() else { return };
    // Outra janela do app aberta ainda usa os arquivos daqui; ela troca quando fechar.
    // Pedido no botão, vale tentar mesmo depois de a troca sozinha ter desistido.
    let pediu = p.depois == Depois::Aberto;
    let vai = motor::diario::sozinho() && (pediu || !p.jeito.com_senha());
    let ja = if vai { atualiza::mais_uma(&pasta(), &p.versao) } else { 0 };
    if vai && (pediu || !atualiza::cansou(ja)) {
        match atualiza::aplicar(&p.jeito, &p.arquivo, p.depois, atualiza::cansou(ja)) {
            Ok(()) => return motor::anota!("trocando para a versão {}", p.versao),
            Err(e) => motor::anota!("não consegui trocar para a versão {}: {e:#}", p.versao),
        }
    }
    // Quem pediu para reiniciar volta para esta versão, em vez de ficar sem app.
    if let Err(e) = atualiza::reabrir(&p.jeito, p.depois) {
        motor::anota!("reabrindo: {e:#}");
    }
}

fn buscar(jeito: &Jeito) -> anyhow::Result<Option<Nova>> {
    let nova = atualiza::procurar(jeito)?;
    if nova.is_none() {
        let _ = std::fs::remove_dir_all(pasta());
    }
    Ok(nova)
}

impl Janela {
    /// O que o botão da versão pronta faz agora.
    pub fn acao_de_atualizar(&self) -> &'static str {
        if self.ch.is_some() { "Sair da chamada e atualizar" } else { "Atualizar agora" }
    }

    pub fn acompanhar_versoes(&self, cx: &mut Context<Self>) {
        let Some(jeito) = self.jeito.clone() else { return };
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(PRIMEIRA).await;
            let mut falta = Duration::ZERO;
            loop {
                // Baixar durante a chamada disputaria a rede com a tela.
                let Ok((quer, ocupada)) = j.update(cx, |j, _| (j.g.atualizar, j.ch.is_some())) else { return };
                if falta.is_zero() && !ocupada {
                    if quer {
                        Self::atualizar(&j, jeito.clone(), false, cx).await;
                    }
                    falta = DE_NOVO;
                }
                // Só na bandeja e fora de chamada ninguém percebe a troca.
                let _ = j.update(cx, |j, cx| {
                    if quer && !j.aberta && j.ch.is_none() && matches!(j.versao, Versao::Pronta(_)) && !jeito.com_senha() {
                        j.trocar_agora(Depois::Escondido, cx);
                    }
                });
                cx.background_executor().timer(ESPERA).await;
                falta = falta.saturating_sub(ESPERA);
            }
        })
        .detach();
    }

    /// O botão "Procurar agora".
    pub fn procurar_versao(&mut self, cx: &mut Context<Self>) {
        let Some(jeito) = self.jeito.clone() else { return };
        if matches!(self.versao, Versao::Procurando | Versao::Baixando(_)) {
            return;
        }
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| Self::atualizar(&j, jeito, true, cx).await).detach();
    }

    async fn atualizar(j: &WeakEntity<Self>, jeito: Jeito, pedido: bool, cx: &mut AsyncApp) {
        let mostrar = |v: Versao, cx: &mut AsyncApp| {
            let _ = j.update(cx, |j, cx| {
                j.versao = v;
                cx.notify();
            });
        };
        let antes = j.update(cx, |j, _| j.versao.clone()).unwrap_or_default();
        if pedido {
            mostrar(Versao::Procurando, cx);
        }
        let como = jeito.clone();
        let nova = match cx.background_spawn(async move { buscar(&como) }).await {
            Ok(Some(n)) => n,
            Ok(None) => return mostrar(Versao::Atual, cx),
            Err(e) => {
                motor::anota!("versões: {e:#}");
                // Sem rede, o que já estava baixado continua valendo.
                let volta = if matches!(antes, Versao::Pronta(_) | Versao::AMao(_)) || !pedido { antes } else { Versao::Falhou };
                return mostrar(volta, cx);
            }
        };
        let versao = nova.versao.clone();
        if jeito == Jeito::AMao || !atualiza::ainda_vale(&pasta(), &versao, &jeito) {
            return mostrar(Versao::AMao(versao), cx);
        }
        if !matches!(&antes, Versao::Pronta(v) if *v == versao) {
            mostrar(Versao::Baixando(versao.clone()), cx);
        }
        match cx.background_spawn(async move { atualiza::baixar(&nova, &pasta()) }).await {
            Ok(arquivo) => {
                *pronta() = Some(Pronta { jeito, versao: versao.clone(), arquivo, depois: Depois::Fechado });
                mostrar(Versao::Pronta(versao), cx);
            }
            Err(e) => {
                motor::anota!("baixando a versão {versao}: {e:#}");
                mostrar(if pedido { Versao::Falhou } else { Versao::Atual }, cx);
            }
        }
    }

    /// Onde quer que esteja, o botão da versão nova passa por aqui.
    pub fn atualizar_agora(&mut self, cx: &mut Context<Self>) {
        match self.versao {
            Versao::Pronta(_) => self.reiniciar(cx),
            Versao::AMao(_) => crate::pacote::abrir(atualiza::PAGINA, cx),
            _ => {}
        }
    }

    /// Em chamada, sai dela antes: quem tocou no botão já decidiu, e o texto dele avisa.
    pub fn reiniciar(&mut self, cx: &mut Context<Self>) {
        if self.ch.is_some() {
            self.sair(cx);
        }
        self.trocar_agora(Depois::Aberto, cx);
    }

    fn trocar_agora(&mut self, depois: Depois, cx: &mut Context<Self>) {
        if let Some(p) = pronta().as_mut() {
            p.depois = depois;
        }
        cx.quit();
    }

    pub fn trocar_atualizar(&mut self, cx: &mut Context<Self>) {
        self.g.atualizar = !self.g.atualizar;
        self.gravar();
        if self.g.atualizar {
            self.procurar_versao(cx);
        } else {
            *pronta() = None;
            self.versao = Versao::Atual;
        }
        cx.notify();
    }
}
