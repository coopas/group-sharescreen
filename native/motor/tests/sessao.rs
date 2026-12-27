mod comum;

use comum::servidor::Servidor;
use motor::{proto::*, sessao::*};
use serde_json::json;
use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering::SeqCst},
    },
    time::Duration,
};
use tokio::{
    sync::mpsc::Receiver,
    time::{sleep, timeout},
};

const EU: &str = "Prova Rust";

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn tempos() -> Tempos {
    Tempos {
        registro: ms(200),
        espera_min: ms(40),
        espera_max: ms(160),
        vivo: ms(150),
        ..Default::default()
    }
}

struct Cena {
    s: Servidor,
    captchas: Arc<AtomicU32>,
}

impl Cena {
    async fn nova() -> Self {
        Self {
            s: Servidor::abrir("127.0.0.1", 0).await.unwrap(),
            captchas: Default::default(),
        }
    }

    fn config(&self, nome: &str) -> Config {
        let conta = self.captchas.clone();
        Config {
            url: self.s.url(),
            nome: nome.into(),
            sala: "priv-teste-000001".into(),
            captcha: Arc::new(move || {
                let n = conta.fetch_add(1, SeqCst) + 1;
                Box::pin(async move { Ok(format!("token-{n}")) })
            }),
            tempos: tempos(),
            conta: None,
            confirmar: false,
        }
    }

    async fn abrir(&self) -> (Sessao, Receiver<Evento>) {
        Sessao::abrir(self.config(EU)).await.unwrap()
    }

    fn captchas(&self) -> u32 {
        self.captchas.load(SeqCst)
    }

    /// Fica quieto por bem mais que a maior espera e confere que ninguém voltou.
    async fn ninguem_volta(&self) {
        let antes = self.s.conexoes();
        sleep(tempos().espera_max * 10).await;
        assert_eq!(self.s.conexoes(), antes, "não podia abrir conexão nova");
    }
}

async fn proximo(ev: &mut Receiver<Evento>) -> Evento {
    timeout(Duration::from_secs(5), ev.recv())
        .await
        .expect("nenhum evento em 5 s")
        .expect("sessão acabou")
}

async fn entrou(ev: &mut Receiver<Evento>) -> (String, Vec<Pessoa>) {
    match proximo(ev).await {
        Evento::Entrou { eu, pessoas } => (eu, pessoas),
        o => panic!("esperava Entrou, veio {o:?}"),
    }
}

async fn ate(o_que: &str, f: impl Fn() -> bool) {
    for _ in 0..250 {
        if f() {
            return;
        }
        sleep(ms(20)).await;
    }
    panic!("não aconteceu em 5 s: {o_que}");
}

#[test]
fn tempos_do_site() {
    let t = Tempos::default();
    let s = Duration::from_secs;
    assert_eq!(t.registro, s(10));
    assert_eq!((t.espera_min, t.espera_max), (s(1), s(10)));
    assert_eq!((t.conectar, t.repetir_qualidade), (s(15), s(20)));
}

#[tokio::test]
async fn entra_e_recebe_a_lista_de_pessoas() {
    let c = Cena::nova().await;
    let (_a, mut ev_a) = Sessao::abrir(c.config("Ana")).await.unwrap();
    let (ana, ninguem) = entrou(&mut ev_a).await;
    assert!(ninguem.is_empty());

    let (b, mut ev_b) = c.abrir().await;
    let (eu, pessoas) = entrou(&mut ev_b).await;
    assert_eq!(
        pessoas
            .iter()
            .map(|p| (p.id.as_str(), p.name.as_str()))
            .collect::<Vec<_>>(),
        [(ana.as_str(), "Ana")]
    );
    assert_eq!(
        proximo(&mut ev_a).await,
        Evento::Chegou(Pessoa {
            id: eu.clone(),
            name: EU.into(),
            role: None,
            screen: false,
            camera: false,
            mic: false,
            conta: None,
            foto: None,
        })
    );
    assert_eq!(c.captchas(), 2, "um por pessoa");

    let m = Midia {
        tier: Some("576p30".into()),
        ..Midia::nova("screen", Papel::Viewer, Tipo::Quality)
    };
    b.enviar(&ana, m.clone());
    assert_eq!(
        proximo(&mut ev_a).await,
        Evento::Midia {
            de: eu.clone(),
            dado: m
        }
    );
    b.sair().await;
    assert_eq!(proximo(&mut ev_a).await, Evento::Saiu(eu));
}

#[tokio::test]
async fn token_de_convidado_registra_de_novo_sem_entrar_duas_vezes() {
    let c = Cena::nova().await;
    let (_s, mut ev) = c.abrir().await;
    entrou(&mut ev).await;
    ate("segundo register", || c.s.recebidas("register").len() == 2).await;
    sleep(ms(300)).await;
    let r = c.s.recebidas("register");
    assert_eq!(r.len(), 2);
    assert!(r[0].get("token").is_none());
    assert_eq!(r[1]["token"], "convidado-c1");
    assert_eq!(c.s.recebidas("join").len(), 1);
    assert_eq!(c.captchas(), 1);
}

#[tokio::test]
async fn sem_resposta_ao_register_tenta_de_novo() {
    let c = Cena::nova().await;
    c.s.modo(|m| m.calar_register = true);
    let (_s, mut ev) = c.abrir().await;
    ate("segunda conexão", || c.s.conexoes() >= 2).await;
    assert_eq!(c.captchas(), 0, "captcha só depois de registrar");
    c.s.modo(|m| m.calar_register = false);
    while !matches!(proximo(&mut ev).await, Evento::Entrou { .. }) {}
}

#[tokio::test]
async fn queda_reconecta_e_reanuncia() {
    let c = Cena::nova().await;
    c.s.modo(|m| m.dar_passe = true);
    let (s, mut ev) = c.abrir().await;
    let (eu, _) = entrou(&mut ev).await;
    s.mostrar("screen", true);
    s.mostrar("mic", true);
    ate("anúncios", || {
        c.s.recebidas("sharing").len() == 1 && c.s.recebidas("mic").len() == 1
    })
    .await;

    c.s.derrubar(EU);
    assert_eq!(proximo(&mut ev).await, Evento::Caiu);
    let (de_novo, _) = entrou(&mut ev).await;
    assert_eq!(de_novo, eu, "volta com o mesmo id, sem deixar fantasma");
    ate("anúncios de novo", || {
        c.s.recebidas("sharing").len() == 2 && c.s.recebidas("mic").len() == 2
    })
    .await;
    assert_eq!(c.s.recebidas("sharing")[1]["screen"], true);
    assert_eq!(c.s.recebidas("mic")[1]["mic"], true);
}

#[tokio::test]
async fn cada_canal_liga_e_desliga_sozinho() {
    let c = Cena::nova().await;
    let (s, mut ev) = c.abrir().await;
    entrou(&mut ev).await;
    for (canal, sim) in [("screen", true), ("camera", true), ("screen", false)] {
        s.mostrar(canal, sim);
    }
    ate("anúncios", || c.s.recebidas("sharing").len() == 3).await;
    let estados: Vec<_> =
        c.s.recebidas("sharing")
            .iter()
            .map(|v| (v["screen"] == true, v["camera"] == true))
            .collect();
    assert_eq!(estados, [(true, false), (true, true), (false, true)]);
}

#[tokio::test]
async fn eventos_repartidos_chegam_a_todos() {
    let c = Cena::nova().await;
    let (_s, ev) = c.abrir().await;
    let mut partes = repartir(ev, 3);
    // Quem sai no meio não pode calar os outros.
    drop(partes.remove(1));
    for p in &mut partes {
        entrou(p).await;
    }
}

#[tokio::test]
async fn conexao_muda_e_dada_como_morta() {
    // Aceita e nunca mais lê nem escreve: é o que sobra quando a rede some sem avisar.
    let escuta = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}/ws", escuta.local_addr().unwrap());
    let c = Cena::nova().await;
    let mut cfg = c.config(EU);
    cfg.url = url;
    cfg.tempos.registro = Duration::from_secs(60);
    let (_s, _ev) = Sessao::abrir(cfg).await.unwrap();
    let (tcp, _) = escuta.accept().await.unwrap();
    let _parado = tokio_tungstenite::accept_async(tcp).await.unwrap();
    timeout(Duration::from_secs(5), escuta.accept())
        .await
        .expect("não desistiu da conexão morta")
        .unwrap();
}

#[tokio::test]
async fn codigo_4000_e_4003_nao_reconectam() {
    for (codigo, motivo) in [(4000, "outra-conexao"), (4003, "banido")] {
        let c = Cena::nova().await;
        let (_s, mut ev) = c.abrir().await;
        entrou(&mut ev).await;
        c.s.fechar(EU, codigo);
        assert_eq!(proximo(&mut ev).await, Evento::Recusado(motivo.into()));
        c.ninguem_volta().await;
    }
}

#[tokio::test]
async fn passe_dispensa_novo_captcha() {
    let c = Cena::nova().await;
    c.s.modo(|m| m.dar_passe = true);
    let (_s, mut ev) = c.abrir().await;
    entrou(&mut ev).await;
    c.s.derrubar(EU);
    assert_eq!(proximo(&mut ev).await, Evento::Caiu);
    entrou(&mut ev).await;
    let j = c.s.recebidas("join");
    assert_eq!(
        (&j[0]["turnstileToken"], j[0].get("captchaPass")),
        (&json!("token-1"), None)
    );
    assert_eq!(
        (&j[1]["turnstileToken"], &j[1]["captchaPass"]),
        (&json!(null), &json!("passe-1"))
    );
    assert_eq!(c.captchas(), 1);
}

#[tokio::test]
async fn passe_recusado_pede_um_captcha() {
    let c = Cena::nova().await;
    c.s.modo(|m| m.dar_passe = true);
    let (_s, mut ev) = c.abrir().await;
    entrou(&mut ev).await;
    c.s.modo(|m| m.pedir_captcha = 1);
    c.s.derrubar(EU);
    assert_eq!(proximo(&mut ev).await, Evento::Caiu);
    entrou(&mut ev).await;
    let j = c.s.recebidas("join");
    assert_eq!(j.len(), 3);
    assert_eq!(
        (&j[2]["turnstileToken"], j[2].get("captchaPass")),
        (&json!("token-2"), None)
    );
    assert_eq!(c.captchas(), 2);
}

#[tokio::test]
async fn token_recusado_nao_repete_sozinho() {
    let c = Cena::nova().await;
    c.s.modo(|m| m.pedir_captcha = 99);
    let (_s, mut ev) = c.abrir().await;
    assert_eq!(proximo(&mut ev).await, Evento::Recusado("captcha".into()));
    c.ninguem_volta().await;
    assert_eq!(c.captchas(), 1);
}

#[tokio::test]
async fn captcha_que_falha_encerra() {
    let c = Cena::nova().await;
    let mut cfg = c.config(EU);
    cfg.captcha = Arc::new(|| Box::pin(async { anyhow::bail!("janela fechada") }));
    let (_s, mut ev) = Sessao::abrir(cfg).await.unwrap();
    assert_eq!(proximo(&mut ev).await, Evento::Recusado("captcha".into()));
    c.ninguem_volta().await;
    assert!(c.s.recebidas("join").is_empty());
}

#[tokio::test]
async fn nome_recusado_nao_insiste() {
    let c = Cena::nova().await;
    c.s.modo(|m| m.recusar_register = Some(false));
    let (_s, mut ev) = c.abrir().await;
    assert_eq!(proximo(&mut ev).await, Evento::Recusado("nome".into()));
    c.ninguem_volta().await;

    let c = Cena::nova().await;
    c.s.modo(|m| m.recusar_register = Some(true));
    let (_s, mut ev) = c.abrir().await;
    ate("tentar de novo", || c.s.conexoes() >= 2).await;
    c.s.modo(|m| m.recusar_register = None);
    while !matches!(proximo(&mut ev).await, Evento::Entrou { .. }) {}
}

#[tokio::test]
async fn outro_aparelho_nao_entra_sozinho() {
    let c = Cena::nova().await;
    c.s.modo(|m| m.recusar_join = Some("other-device".into()));
    let (_s, mut ev) = c.abrir().await;
    assert_eq!(
        proximo(&mut ev).await,
        Evento::Recusado("other-device".into())
    );
    c.ninguem_volta().await;
    assert_eq!(c.s.recebidas("join").len(), 1);
}

#[tokio::test]
async fn limites_param_o_video() {
    let c = Cena::nova().await;
    let (_s, mut ev) = c.abrir().await;
    entrou(&mut ev).await;
    for (msg, evento) in [
        (
            json!({"type":"guest-broadcast-limit","limitSeconds":7200,"ended":true}),
            Evento::PararVideo("limite-de-convidado".into()),
        ),
        (
            json!({"type":"room-permission-denied","permission":"screen"}),
            Evento::Negado("screen".into()),
        ),
    ] {
        c.s.mandar(EU, msg);
        assert_eq!(proximo(&mut ev).await, evento);
    }
}

#[tokio::test]
async fn servidor_lotado_e_dito_e_respeitado() {
    let c = Cena::nova().await;
    c.s.modo(|m| m.recusar_conexao = Some((429, 1)));
    let (_s, mut ev) = c.abrir().await;
    let Evento::Esperando { motivo, espera } = proximo(&mut ev).await else {
        panic!("não disse por que não conectou")
    };
    assert_eq!(motivo, "HTTP 429");
    assert!(
        espera >= Duration::from_secs(1),
        "ignorou o retry-after: {espera:?}"
    );
    sleep(ms(800)).await;
    assert_eq!(c.s.recusadas(), 1, "insistiu antes da hora");
    c.s.modo(|m| m.recusar_conexao = None);
    entrou(&mut ev).await;
}

#[tokio::test]
async fn conexao_proibida_nao_insiste() {
    let c = Cena::nova().await;
    c.s.modo(|m| m.recusar_conexao = Some((403, 0)));
    let (_s, mut ev) = c.abrir().await;
    assert_eq!(proximo(&mut ev).await, Evento::Recusado("HTTP 403".into()));
    c.ninguem_volta().await;
    assert_eq!(c.s.recusadas(), 1);
}

#[tokio::test]
async fn sair_avisa_antes_de_fechar() {
    let c = Cena::nova().await;
    let (s, mut ev) = c.abrir().await;
    entrou(&mut ev).await;
    s.sair().await;
    ate("leave", || {
        c.s.ultima().is_some_and(|u| u["type"] == "leave")
    })
    .await;
    c.ninguem_volta().await;
}

#[tokio::test]
async fn anuncio_pausa_e_o_servidor_libera() {
    let c = Cena::nova().await;
    let (s, mut ev) = c.abrir().await;
    entrou(&mut ev).await;
    c.s.mandar(EU, json!({"type":"broadcast-ad-gate","totalSeconds":30}));
    assert_eq!(proximo(&mut ev).await, Evento::Anuncio(true));
    s.dizer(ParaServidor::SemAnuncio);
    ate("resposta do anúncio", || {
        c.s.recebidas("ad-gate-no-ad").len() == 1
    })
    .await;
    c.s.mandar(EU, json!({"type":"broadcast-ad-gate-cleared"}));
    assert_eq!(proximo(&mut ev).await, Evento::Anuncio(false));
}

#[tokio::test]
async fn conversa_vai_e_volta() {
    let c = Cena::nova().await;
    let (a, mut ev) = c.abrir().await;
    entrou(&mut ev).await;
    a.dizer(ParaServidor::Chat { texto: "oi".into() });
    let Evento::Mensagem(m) = proximo(&mut ev).await else {
        panic!("não é mensagem")
    };
    assert_eq!((m.nome.as_str(), m.texto.as_str()), (EU, "oi"));
    let (_b, mut ev_b) = Sessao::abrir(c.config("Ana")).await.unwrap();
    entrou(&mut ev_b).await;
    assert_eq!(
        proximo(&mut ev_b).await,
        Evento::Conversa(vec![m]),
        "quem chega vê o que já foi dito"
    );
}

#[tokio::test]
async fn microfone_e_tela_dos_outros_mudam() {
    let c = Cena::nova().await;
    let (a, mut ev_a) = Sessao::abrir(c.config("Ana")).await.unwrap();
    let (ana, _) = entrou(&mut ev_a).await;
    let (_b, mut ev) = c.abrir().await;
    entrou(&mut ev).await;
    a.mostrar("mic", true);
    assert_eq!(
        proximo(&mut ev).await,
        Evento::Mic {
            id: ana.clone(),
            mic: true
        }
    );
    a.mostrar("screen", true);
    assert_eq!(
        proximo(&mut ev).await,
        Evento::Mostra {
            id: ana,
            ligado: Ligado {
                screen: true,
                camera: false
            },
            anuncio: false
        }
    );
}

#[tokio::test]
async fn expulso_nao_volta() {
    let c = Cena::nova().await;
    let (_s, mut ev) = c.abrir().await;
    entrou(&mut ev).await;
    c.s.mandar(EU, json!({"type":"room-removed","banned":false}));
    assert_eq!(proximo(&mut ev).await, Evento::Recusado("removido".into()));
    c.ninguem_volta().await;
}

#[tokio::test]
async fn conta_vai_no_registro() {
    let c = Cena::nova().await;
    let (_s, mut ev) = Sessao::abrir(Config {
        conta: Some("minha-conta".into()),
        ..c.config(EU)
    })
    .await
    .unwrap();
    entrou(&mut ev).await;
    assert_eq!(c.s.recebidas("register")[0]["token"], "minha-conta");
}
