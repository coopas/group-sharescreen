//! O editor de temas: a janela inteira já é a prévia, e nada é guardado até a pessoa salvar.

use crate::{
    cores,
    janela::{Dialogo, Janela},
    roteiro,
    telas::{Cx, amostra, botao, botao_icone, caixa, coluna, dica, icone, linha, regua, secao, titulo},
    temas::{self, CORES, Estilo, MEDIDAS, Tema, canto, letra},
};
use gpui::{
    AnyElement, AppContext, AsyncApp, ClipboardItem, Context, Div, FontWeight, Hsla, InteractiveElement, IntoElement,
    ParentElement, PathPromptOptions, SharedString, StatefulInteractiveElement, Styled, WeakEntity, div,
    prelude::FluentBuilder, px,
};
use std::time::Duration;

pub struct Editor {
    /// O arquivo que está sendo mudado. Vazio: um tema novo.
    id: Option<String>,
    pub tema: Tema,
    antes_escuro: bool,
    /// Qual linha de `CORES` está nas réguas.
    cor: usize,
    /// As fontes deste computador.
    fontes: Vec<String>,
}

/// As partes de uma cor, de 0 a 1.
type Parte = (&'static str, fn(&mut Hsla) -> &mut f32);
const PARTES: [Parte; 4] =
    [("Matiz", |c| &mut c.h), ("Saturação", |c| &mut c.s), ("Luz", |c| &mut c.l), ("Opacidade", |c| &mut c.a)];

const OLHAR: Duration = Duration::from_secs(2);

impl Janela {
    pub fn tema_em_uso(&self) -> Option<&Tema> {
        if let Some(e) = &self.editor {
            return Some(&e.tema);
        }
        let id = self.g.tema.as_ref()?;
        self.temas.iter().find(|(i, _)| i == id).map(|(_, t)| t)
    }

    pub fn com_tema(&self) -> bool {
        self.tema_em_uso().is_some()
    }

    fn ler_temas(&mut self) {
        let (temas, erros) = temas::todos(&self.pasta);
        erros.iter().for_each(|e| motor::anota!("tema {e}"));
        self.temas = temas;
    }

    /// Quem muda um arquivo da pasta, à mão ou com uma IA, vê o resultado na hora.
    pub fn acompanhar_temas(&self, cx: &mut Context<Self>) {
        let base = self.pasta.clone();
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            let mut antes = temas::marca_da_pasta(&base);
            let mut minuto = Duration::ZERO;
            loop {
                cx.background_executor().timer(OLHAR).await;
                match j.update(cx, |j, _| j.aberta) {
                    Ok(true) => {}
                    Ok(false) => continue,
                    Err(_) => return,
                }
                minuto += OLHAR;
                if minuto >= crate::no_tema::MINUTO / 6 {
                    minuto = Duration::ZERO;
                    let _ = j.update(cx, |j, cx| j.virou_o_minuto(cx));
                }
                let b = base.clone();
                let agora = cx.background_spawn(async move { temas::marca_da_pasta(&b) }).await;
                if agora == antes {
                    continue;
                }
                antes = agora;
                let certo = j.update(cx, |j, cx| {
                    j.ler_temas();
                    // A imagem pode ter mudado com o mesmo nome.
                    j.imagem_de = None;
                    j.do_tema.de = None;
                    j.pintar(cx);
                });
                if certo.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    pub fn buscar_imagem_do_tema(&mut self, e: &Estilo, cx: &mut Context<Self>) {
        let id = self.g.tema.clone().unwrap_or_default();
        let quer = e.imagem.clone().map(|n| (n, e.imagem_desfoque as u32));
        if quer == self.imagem_de {
            return;
        }
        self.imagem_de.clone_from(&quer);
        let Some((nome, desfoque)) = quer.clone() else {
            if let Some(v) = self.imagem_do_tema.take() {
                cx.drop_image(v, None);
            }
            return;
        };
        let base = self.pasta.clone();
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            // Arrastar a régua do desfoque passa por muitos valores: só o último é preparado.
            cx.background_executor().timer(Duration::from_millis(120)).await;
            if !matches!(j.update(cx, |j, _| j.imagem_de == quer), Ok(true)) {
                return;
            }
            let i = cx.background_spawn(async move { temas::imagem(&base, &id, &nome, desfoque as f32) }).await;
            let _ = j.update(cx, |j, cx| {
                if j.imagem_de != quer {
                    return;
                }
                let nova = i.inspect_err(|e| motor::anota!("imagem do tema: {e:#}")).ok();
                if let Some(v) = std::mem::replace(&mut j.imagem_do_tema, nova) {
                    cx.drop_image(v, None);
                }
                cx.notify();
            });
        })
        .detach();
    }

    // --- o que cada botão faz ---

    pub fn usar_tema(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.g.tema = id;
        self.gravar();
        self.pintar(cx);
    }

    /// Abre o editor com um tema guardado, ou com uma cópia do que está na tela.
    pub fn editar_tema(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        let guardado = id.as_ref().and_then(|id| self.temas.iter().find(|(i, _)| i == id)).map(|(_, t)| t.clone());
        let tema = guardado.unwrap_or_else(|| Tema {
            nome: String::new(),
            autor: self.nome(),
            escuro: self.escuro,
            cores: self.cores,
            estilo: self.tema_em_uso().map(|t| t.estilo.clone()).unwrap_or_default(),
        });
        let cor = CORES.iter().position(|c| c.chave == "destaque").unwrap_or(0);
        self.campos.tema.update(cx, |c, cx| c.por(&tema.nome, cx));
        self.campos.fonte.update(cx, |c, cx| c.por(&tema.estilo.fonte, cx));
        let mut fontes = cx.text_system().all_font_names();
        fontes.retain(|f| !f.starts_with(['.', '@']) && f != temas::FONTE);
        fontes.insert(0, temas::FONTE.into());
        self.editor = Some(Editor { id, tema, antes_escuro: self.escuro, cor, fontes });
        self.escolher_cor(cor, cx);
        self.pintar(cx);
    }

    fn escolher_cor(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(e) = &mut self.editor else { return };
        e.cor = i;
        let hex = temas::em_hex(*(CORES[i].em)(&mut e.tema.cores));
        self.campos.cor.update(cx, |c, cx| c.por(&hex, cx));
        cx.notify();
    }

    fn mudar_cor(&mut self, f: impl FnOnce(&mut Hsla), cx: &mut Context<Self>) {
        let Some(e) = &mut self.editor else { return };
        f((CORES[e.cor].em)(&mut e.tema.cores));
        let i = e.cor;
        self.escolher_cor(i, cx);
        self.pintar(cx);
    }

    /// O código da cor digitado ou colado no campo.
    pub fn cor_escrita(&mut self, cx: &mut Context<Self>) {
        let Some(nova) = temas::de_hex(&self.campos.cor.read(cx).texto()) else { return };
        let Some(e) = &mut self.editor else { return };
        let cor = (CORES[e.cor].em)(&mut e.tema.cores);
        // Compara o código: a volta pelo hexadecimal perderia o matiz de um cinza que está nas réguas.
        if temas::em_hex(*cor) != temas::em_hex(nova) {
            *cor = nova;
            self.pintar(cx);
        }
    }

    pub fn fonte_escrita(&mut self, cx: &mut Context<Self>) {
        let t = self.campos.fonte.read(cx).texto().to_lowercase();
        let Some(e) = &mut self.editor else { return };
        // Enquanto se digita, só vale uma fonte que existe.
        let Some(f) = e.fontes.iter().find(|f| f.to_lowercase() == t) else { return };
        if *e.tema.estilo.fonte != **f {
            e.tema.estilo.fonte = f.clone().into();
            self.pintar(cx);
        }
    }

    fn montar_do_destaque(&mut self, escuro: bool, cx: &mut Context<Self>) {
        let Some(e) = &mut self.editor else { return };
        let i = e.cor;
        // De cinza não sai matiz nenhum, e a cor escolhida nas réguas é a que a pessoa está olhando.
        let de = e.tema.cores.destaque;
        (e.tema.cores, e.tema.escuro) = (cores::da_cor(escuro, de), escuro);
        self.escolher_cor(i, cx);
        self.pintar(cx);
    }

    fn largar_editor(&mut self, cx: &mut Context<Self>) {
        if let Some(e) = self.editor.take() {
            self.escuro = e.antes_escuro;
        }
        self.pintar(cx);
        // A imagem escolhida e não usada não fica ocupando o disco.
        temas::limpar_imagens(&self.pasta);
    }

    fn salvar_tema(&mut self, cx: &mut Context<Self>) {
        let nome = self.campos.tema.read(cx).texto();
        if nome.is_empty() {
            return self.recado("Dê um nome ao tema para salvar.", cx);
        }
        let Some(e) = &mut self.editor else { return };
        e.tema.nome = nome;
        // Quem lê o arquivo completa o que falta com a paleta deste lado.
        e.tema.escuro = cores::contraste(e.tema.cores.folha[0], gpui::black()) < 5.;
        let id = e.id.clone().unwrap_or_else(|| temas::apelido_livre(&self.pasta, &e.tema.nome));
        if let Err(x) = temas::gravar(&self.pasta, &id, &e.tema) {
            motor::anota!("salvar o tema: {x:#}");
            return self.recado("Não consegui salvar o tema neste computador.", cx);
        }
        self.ler_temas();
        self.g.tema = Some(id);
        self.gravar();
        self.largar_editor(cx);
        self.recado("Tema salvo.", cx);
    }

    pub fn apagar_tema(&mut self, id: &str, cx: &mut Context<Self>) {
        self.dialogo = None;
        if let Err(x) = temas::apagar(&self.pasta, id) {
            motor::anota!("apagar o tema: {x:#}");
            return self.recado("Não consegui apagar o tema.", cx);
        }
        self.ler_temas();
        if self.g.tema.as_deref() == Some(id) {
            self.usar_tema(None, cx);
        }
        self.recado("Tema apagado.", cx);
    }

    fn copiar_tema(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(p) = temas::pasta_de(&self.pasta, id) {
            return match roteiro::juntar(&p) {
                Ok(t) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(t));
                    self.recado("Tema copiado inteiro. Quem receber usa \"Colar tema\".", cx);
                }
                Err(e) => self.recado(format!("Não deu para copiar: {e:#}. Mande a pasta dele, em \"Abrir pasta\"."), cx),
            };
        }
        let Some((_, t)) = self.temas.iter().find(|(i, _)| i == id) else { return };
        let imagem = t.estilo.imagem.is_some();
        cx.write_to_clipboard(ClipboardItem::new_string(t.escrever()));
        self.recado(
            if imagem {
                "Tema copiado. A imagem de fundo não vai junto: mande o arquivo dela à parte."
            } else {
                "Tema copiado. Quem receber usa \"Colar tema\"."
            },
            cx,
        );
    }

    fn colar_tema(&mut self, cx: &mut Context<Self>) {
        let texto = cx.read_from_clipboard().and_then(|i| i.text()).unwrap_or_default();
        if texto.trim().is_empty() {
            return self.recado("Copie o texto de um tema e toque aqui de novo.", cx);
        }
        let aviso = |titulo: &str, texto: String| Some(Dialogo::Aviso { titulo: titulo.into(), texto });
        match roteiro::separar(&texto) {
            Ok(l) if l.is_empty() => {}
            Ok(l) => {
                self.dialogo = match self.instalar_codigo(&l, cx) {
                    Ok(nome) => aviso(
                        &format!("\"{nome}\" em uso"),
                        "Este tema tem código: ele decide onde fica cada coisa e o que está escrito em cada botão. Não abre arquivos nem usa \
                         a internet, mas use só os de quem você confia. Ctrl+Shift+T tira o tema a qualquer momento."
                            .into(),
                    ),
                    Err(e) => aviso("Não consegui usar esse tema", format!("{e:#}")),
                };
                return cx.notify();
            }
            Err(e) => {
                self.dialogo = aviso("Não consegui usar esse tema", format!("{e:#}"));
                return cx.notify();
            }
        }
        match Tema::ler(&texto) {
            Err(e) => self.dialogo = aviso("Não consegui usar esse tema", format!("{e:#}")),
            Ok((t, avisos)) => {
                let id = temas::apelido_livre(&self.pasta, &t.nome);
                if let Err(x) = temas::gravar(&self.pasta, &id, &t) {
                    motor::anota!("colar o tema: {x:#}");
                    return self.recado("Não consegui salvar o tema neste computador.", cx);
                }
                self.ler_temas();
                self.usar_tema(Some(id), cx);
                if avisos.is_empty() {
                    self.recado(format!("Tema \"{}\" em uso.", t.nome), cx);
                } else {
                    let mut l = avisos.iter().take(8).cloned().collect::<Vec<_>>().join("; ");
                    if avisos.len() > 8 {
                        l += &format!("; e mais {}", avisos.len() - 8);
                    }
                    self.dialogo = aviso("O tema entrou, com ressalvas", format!("O que não entendi ficou como na paleta de fábrica: {l}."));
                }
            }
        }
        cx.notify();
    }

    /// Põe um tema com código em uma pasta nova e passa a usar.
    fn instalar_codigo(&mut self, arquivos: &[(impl AsRef<str>, impl AsRef<[u8]>)], cx: &mut Context<Self>) -> anyhow::Result<String> {
        let ficha = arquivos.iter().find(|(n, _)| n.as_ref() == roteiro::FICHA).map(|(_, b)| String::from_utf8_lossy(b.as_ref()));
        let (t, _) = Tema::ler(&ficha.unwrap_or_default())?;
        let p = temas::preparar(&self.pasta)?;
        let nome = temas::apelido_livre(&self.pasta, &t.nome);
        roteiro::gravar(&p.join(&nome), arquivos)?;
        self.ler_temas();
        self.usar_tema(Some(temas::id_da_pasta(&nome)), cx);
        Ok(t.nome)
    }

    /// Um dos que vêm no app. O que já está na pasta não é copiado de novo: a pessoa pode ter mudado.
    fn usar_pronto(&mut self, p: &'static roteiro::Pronto, cx: &mut Context<Self>) {
        self.som(crate::sons::Som::Toque);
        let nome = Tema::ler(p.texto(roteiro::FICHA)).map(|(t, _)| t.nome).unwrap_or_default();
        if let Some((id, _)) = self.temas.iter().find(|(id, t)| t.nome == nome && temas::pasta_de(&self.pasta, id).is_some()) {
            let id = id.clone();
            return self.usar_tema(Some(id), cx);
        }
        match self.instalar_codigo(p.arquivos, cx) {
            Ok(n) => self.recado(format!("\"{n}\" em uso. Ctrl+Shift+T volta ao normal."), cx),
            Err(e) => self.recado(format!("Não consegui copiar o tema: {e:#}"), cx),
        }
    }

    fn comecar_codigo(&mut self, cx: &mut Context<Self>) {
        match self.instalar_codigo(roteiro::PRONTOS[0].arquivos, cx) {
            Ok(_) => {
                if let Some(p) = self.g.tema.as_ref().and_then(|id| temas::pasta_de(&self.pasta, id)) {
                    crate::pacote::abrir_pasta(&p, cx);
                }
                self.recado("Modelo criado e em uso. Mude o arquivo tela.rhai e veja o app mudar.", cx);
            }
            Err(e) => self.recado(format!("Não consegui criar o tema: {e:#}"), cx),
        }
    }

    fn copiar_guia_do_codigo(&mut self, cx: &mut Context<Self>) {
        let pedido = "Crie um tema com código para o aplicativo Go Live Rust seguindo os dois guias abaixo. Antes, pergunte como eu \
                      quero o app, se eu ainda não disse. Responda com todos os arquivos em um texto só, cada um começando com uma \
                      linha \"=== nome ===\".\n\n";
        let ficha = "\n\n---\n\nO formato do tema.json:\n\n";
        cx.write_to_clipboard(ClipboardItem::new_string(format!("{pedido}{}{ficha}{}", temas::GUIA_CODIGO, temas::GUIA)));
        self.recado("Guia copiado. Cole em uma IA, diga como quer o app e volte com a resposta em \"Colar tema\".", cx);
    }

    fn copiar_guia(&mut self, cx: &mut Context<Self>) {
        let pedido = "Crie um tema para o aplicativo Go Live Rust seguindo o guia abaixo. Antes, pergunte como eu quero \
                      o tema, se eu ainda não disse. Responda com um único bloco JSON.\n\n";
        cx.write_to_clipboard(ClipboardItem::new_string(format!("{pedido}{}", temas::GUIA)));
        self.recado("Guia copiado. Cole em uma IA, peça o tema e volte com a resposta em \"Colar tema\".", cx);
    }

    fn abrir_pasta_dos_temas(&mut self, cx: &mut Context<Self>) {
        match temas::preparar(&self.pasta) {
            Ok(p) => crate::pacote::abrir_pasta(&p, cx),
            Err(e) => {
                motor::anota!("pasta de temas: {e:#}");
                self.recado("Não consegui abrir a pasta de temas.", cx);
            }
        }
    }

    fn escolher_imagem(&mut self, cx: &mut Context<Self>) {
        let escolha = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Usar esta imagem".into()),
        });
        let base = self.pasta.clone();
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            let Ok(Ok(Some(f))) = escolha.await else { return };
            let Some(f) = f.into_iter().next() else { return };
            let r = cx.background_spawn(async move { temas::trazer_imagem(&base, &f) }).await;
            let _ = j.update(cx, |j, cx| match (r, &mut j.editor) {
                (Ok(n), Some(e)) => {
                    e.tema.estilo.imagem = Some(n);
                    // Com os painéis opacos a imagem quase não aparece.
                    for c in e.tema.cores.painel.iter_mut().chain(&mut e.tema.cores.folha) {
                        c.a = c.a.min(0.85);
                    }
                    j.pintar(cx);
                }
                (Ok(_), None) => temas::limpar_imagens(&j.pasta),
                (Err(x), _) => j.recado(format!("Não deu para usar: {x:#}."), cx),
            });
        })
        .detach();
    }

    // --- o desenho ---

    pub fn temas_da_pessoa(&self, cx: &mut Cx) -> impl IntoElement + use<> {
        let c = self.cores;
        let cartoes = self.temas.iter().enumerate().map(|(i, (id, t))| {
            let aqui = self.g.tema.as_ref() == Some(id);
            let (usa, edita, copia, apaga) = (id.clone(), id.clone(), id.clone(), id.clone());
            let acao = |chave: &'static str, desenho, nome: &'static str| {
                botao_icone((chave, i), desenho, c.suave, &c).size(px(30.)).tooltip(dica(nome, &c))
            };
            let nome = t.nome.clone();
            coluna()
                .w(px(112.))
                .gap(px(4.))
                .child(
                    coluna()
                        .id(("tema", i))
                        .gap(px(6.))
                        .cursor_pointer()
                        .child(amostra(&t.cores, aqui, &c))
                        .child(
                            div()
                                .text_center()
                                .truncate()
                                .text_size(letra(13.))
                                .when(aqui, |d| d.font_weight(FontWeight::SEMIBOLD))
                                .child(t.nome.clone()),
                        )
                        .on_click(cx.listener(move |j, _, _, cx| {
                            j.som(crate::sons::Som::Toque);
                            j.usar_tema(Some(usa.clone()), cx)
                        })),
                )
                .child(
                    linha()
                        .justify_center()
                        .child(
                            acao("tema-edita", "lapis", "Editar")
                                .on_click(cx.listener(move |j, _, _, cx| j.editar_tema(Some(edita.clone()), cx))),
                        )
                        .child(
                            acao("tema-copia", "copiar", "Copiar para mandar a alguém")
                                .on_click(cx.listener(move |j, _, _, cx| j.copiar_tema(&copia, cx))),
                        )
                        .child(acao("tema-apaga", "fechar", "Apagar").on_click(cx.listener(move |j, _, _, cx| {
                            j.dialogo = Some(Dialogo::ApagarTema { id: apaga.clone(), nome: nome.clone() });
                            cx.notify();
                        }))),
                )
        });
        coluna()
            .gap(px(10.))
            .pt(px(6.))
            .child(secao("Seus temas", &c))
            .child(div().text_size(letra(13.)).text_color(c.fraca).child(
                "Mude cada cor, os cantos, a fonte e o fundo. Ou copie o guia, peça o tema a uma IA e cole a resposta.",
            ))
            .when(!self.temas.is_empty(), |d| d.child(linha().items_start().flex_wrap().gap(px(10.)).children(cartoes)))
            .child(
                linha()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(botao("tema-novo", "Criar tema", true, &c).on_click(cx.listener(|j, _, _, cx| j.editar_tema(None, cx))))
                    .child(botao("tema-cola", "Colar tema", false, &c).on_click(cx.listener(|j, _, _, cx| j.colar_tema(cx))))
                    .child(
                        botao("tema-guia", "Copiar guia para IA", false, &c)
                            .on_click(cx.listener(|j, _, _, cx| j.copiar_guia(cx))),
                    )
                    .child(
                        botao("tema-pasta", "Abrir pasta", false, &c)
                            .on_click(cx.listener(|j, _, _, cx| j.abrir_pasta_dos_temas(cx))),
                    ),
            )
            .child(self.temas_com_codigo(cx))
    }

    fn temas_com_codigo(&self, cx: &mut Cx) -> impl IntoElement + use<> {
        let c = self.cores;
        let prontos = roteiro::PRONTOS[1..].iter().filter_map(|p| Some((p, Tema::ler(p.texto(roteiro::FICHA)).ok()?.0)));
        let prontos: Vec<_> = prontos
            .map(|(p, t)| {
                coluna()
                    .id(p.id)
                    .w(px(136.))
                    .gap(px(6.))
                    .cursor_pointer()
                    .child(amostra(&t.cores, false, &c))
                    .child(div().text_center().truncate().text_size(letra(13.)).child(t.nome))
                    .on_click(cx.listener(move |j, _, _, cx| j.usar_pronto(p, cx)))
            })
            .collect();
        coluna()
            .gap(px(10.))
            .pt(px(10.))
            .child(secao("Temas com código", &c))
            .child(div().text_size(letra(13.)).text_color(c.fraca).child(
                "Mudam tudo: onde fica cada coisa, os ícones, a interface inteira. Use um destes, mexa na cópia que fica na sua pasta, ou peça um a uma IA. Ctrl+Shift+T volta ao normal.",
            ))
            .child(linha().items_start().flex_wrap().gap(px(10.)).children(prontos))
            .child(
                linha()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(botao("codigo-novo", "Começar um tema", false, &c).on_click(cx.listener(|j, _, _, cx| j.comecar_codigo(cx))))
                    .child(
                        botao("codigo-guia", "Copiar guia do código para IA", false, &c)
                            .on_click(cx.listener(|j, _, _, cx| j.copiar_guia_do_codigo(cx))),
                    ),
            )
    }

    pub fn editor_de_tema(&self, cx: &mut Cx) -> AnyElement {
        let c = self.cores;
        let Some(e) = &self.editor else { return div().into_any_element() };
        coluna()
            .size_full()
            .p(px(24.))
            .gap(px(14.))
            .child(
                linha()
                    .flex_none()
                    .gap(px(10.))
                    .child(titulo(if e.id.is_some() { "Editar tema" } else { "Criar tema" }).flex_none())
                    .child(caixa(&self.campos.tema, &c).flex_1().min_w(px(120.)))
                    .child(botao("tema-larga", "Descartar", false, &c).on_click(cx.listener(|j, _, _, cx| j.largar_editor(cx))))
                    .child(botao("tema-salva", "Salvar", true, &c).on_click(cx.listener(|j, _, _, cx| j.salvar_tema(cx)))),
            )
            .child(
                linha()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .gap(px(16.))
                    .child(
                        coluna()
                            .id("tema-partes")
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .gap(px(14.))
                            .overflow_y_scroll()
                            .child(self.lista_de_cores(e, cx))
                            .child(self.estilo_do_tema(e, cx)),
                    )
                    .child(self.cor_nas_reguas(e, cx)),
            )
            .into_any_element()
    }

    fn lista_de_cores(&self, e: &Editor, cx: &mut Cx) -> Div {
        let c = self.cores;
        let mut cores = e.tema.cores;
        let mut grupos: Vec<(&str, Vec<AnyElement>)> = vec![];
        for (i, x) in CORES.iter().enumerate() {
            let aqui = i == e.cor;
            let passa = c.destaque_leve;
            let ficha = linha()
                .id(("cor", i))
                .h(px(36.))
                .pl(px(6.))
                .pr(px(12.))
                .gap(px(8.))
                .rounded(canto(11.))
                .border_2()
                .border_color(if aqui { c.destaque } else { gpui::transparent_black() })
                .bg(if aqui { c.destaque_leve } else { c.ficha })
                .cursor_pointer()
                .hover(move |s| s.bg(passa))
                .child(div().size(px(22.)).flex_none().rounded(canto(7.)).border_1().border_color(c.borda).bg(*(x.em)(&mut cores)))
                .child(div().text_size(letra(13.)).child(x.nome))
                .on_click(cx.listener(move |j, _, _, cx| j.escolher_cor(i, cx)))
                .into_any_element();
            match grupos.last_mut().filter(|g| g.0 == x.grupo) {
                Some(g) => g.1.push(ficha),
                None => grupos.push((x.grupo, vec![ficha])),
            }
        }
        coluna()
            .flex_none()
            .gap(px(12.))
            .child(
                linha()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(div().text_size(letra(13.)).text_color(c.fraca).child("Montar tudo a partir do destaque:"))
                    .children([("Claro", false), ("Escuro", true)].map(|(n, escuro)| {
                        botao(SharedString::from(format!("monta-{n}")), n, false, &c)
                            .h(px(32.))
                            .px(px(12.))
                            .text_size(letra(13.))
                            .on_click(cx.listener(move |j, _, _, cx| j.montar_do_destaque(escuro, cx)))
                    })),
            )
            .children(grupos.into_iter().map(|(nome, l)| {
                coluna().gap(px(6.)).child(secao(nome, &c)).child(linha().flex_wrap().gap(px(6.)).children(l))
            }))
    }

    fn cor_nas_reguas(&self, e: &Editor, cx: &mut Cx) -> impl IntoElement + use<> {
        let c = self.cores;
        let x = &CORES[e.cor];
        let mut cores = e.tema.cores;
        let mut cor = *(x.em)(&mut cores);
        let dificeis = e.tema.dificeis();
        coluna()
            .id("tema-cor")
            .w(px(280.))
            .flex_none()
            .max_h_full()
            .p(px(16.))
            .gap(px(10.))
            .rounded(canto(16.))
            .bg(c.cartao)
            .border_1()
            .border_color(c.borda)
            .overflow_y_scroll()
            .child(
                linha()
                    .gap(px(10.))
                    .child(div().size(px(40.)).flex_none().rounded(canto(12.)).border_1().border_color(c.borda).bg(cor))
                    .child(div().flex_1().min_w_0().text_size(letra(16.)).font_weight(FontWeight::SEMIBOLD).child(x.nome)),
            )
            .child(div().text_size(letra(13.)).text_color(c.fraca).child(x.para))
            .child(caixa(&self.campos.cor, &c).flex_none())
            .children(PARTES.map(|(nome, parte)| {
                let v = *parte(&mut cor);
                let mostra = if nome == "Matiz" { format!("{:.0}°", v * 360.) } else { format!("{:.0}%", v * 100.) };
                self.ajuste(nome, mostra, v, cx, move |j, v, cx| j.mudar_cor(|c| *parte(c) = v, cx))
            }))
            .when(!dificeis.is_empty(), |d| {
                d.child(
                    coluna()
                        .p(px(10.))
                        .gap(px(4.))
                        .rounded(canto(12.))
                        .bg(c.ficha)
                        .text_size(letra(12.))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child("Difícil de ler (o bom é 4,5 ou mais)"))
                        .children(dificeis.into_iter().map(|t| div().text_color(c.suave).child(t))),
                )
            })
    }

    /// Nome, valor e régua.
    fn ajuste(&self, nome: &'static str, mostra: String, v: f32, cx: &mut Cx, muda: impl Fn(&mut Janela, f32, &mut Cx) + 'static) -> Div {
        let c = self.cores;
        coluna()
            .child(
                linha()
                    .justify_between()
                    .text_size(letra(13.))
                    .child(nome)
                    .child(div().text_color(c.fraca).child(mostra)),
            )
            .child(linha().child(regua(format!("t-{nome}").into(), v, &c, cx, muda)))
    }

    fn estilo_do_tema(&self, e: &Editor, cx: &mut Cx) -> Div {
        let c = self.cores;
        let mut estilo = e.tema.estilo.clone();
        let com_imagem = estilo.imagem.is_some();
        let medidas = MEDIDAS.iter().filter(|m| com_imagem || !m.chave.starts_with("imagem")).map(|m| {
            let v = *(m.em)(&mut estilo);
            let mostra = match m.unidade {
                "%" => format!("{:.0}%", v * 100.),
                u => format!("{v:.0}{u}"),
            };
            self.ajuste(m.nome, mostra, (v - m.de) / (m.ate - m.de), cx, move |j, x, cx| {
                if let Some(e) = &mut j.editor {
                    let v = ((m.de + x * (m.ate - m.de)) / m.passo).round() * m.passo;
                    *(m.em)(&mut e.tema.estilo) = v;
                    j.pintar(cx);
                }
            })
            .w(px(200.))
            .id(m.chave)
            .tooltip(dica(m.para, &c))
        });
        let medidas: Vec<_> = medidas.collect();
        let escrito = self.campos.fonte.read(cx).texto().to_lowercase();
        let existe = e.fontes.iter().any(|f| f.to_lowercase() == escrito);
        let parecidas = e.fontes.iter().filter(|f| f.to_lowercase() != escrito && (existe || f.to_lowercase().contains(&escrito)));
        let parecidas: Vec<_> = parecidas
            .take(8)
            .enumerate()
            .map(|(i, f)| {
                let vai = f.clone();
                botao(("fonte", i), f.clone(), false, &c)
                    .h(px(32.))
                    .px(px(12.))
                    .text_size(letra(13.))
                    .font_family(SharedString::from(f.clone()))
                    .on_click(cx.listener(move |j, _, _, cx| j.campos.fonte.update(cx, |x, cx| x.por(&vai, cx))))
            })
            .collect();
        coluna()
            .flex_none()
            .gap(px(12.))
            .child(secao("Forma e movimento", &c))
            .child(linha().items_start().flex_wrap().gap(px(16.)).children(medidas))
            .child(secao("Imagem de fundo", &c))
            .child(
                linha()
                    .gap(px(8.))
                    .child(
                        botao("tema-imagem", if com_imagem { "Trocar imagem" } else { "Escolher imagem" }, false, &c)
                            .on_click(cx.listener(|j, _, _, cx| j.escolher_imagem(cx))),
                    )
                    .when(com_imagem, |d| {
                        d.child(botao("tema-sem-imagem", "Tirar", false, &c).on_click(cx.listener(|j, _, _, cx| {
                            if let Some(e) = &mut j.editor {
                                e.tema.estilo.imagem = None;
                            }
                            j.pintar(cx);
                        })))
                    }),
            )
            .child(secao("Fonte", &c))
            .child(caixa(&self.campos.fonte, &c).flex_none().when(existe, |d| d.child(icone("certo", c.ok))))
            .when(!existe && parecidas.is_empty(), |d| {
                d.child(div().text_size(letra(13.)).text_color(c.fraca).child("Essa fonte não está instalada neste computador."))
            })
            .child(linha().flex_wrap().gap(px(6.)).children(parecidas))
    }
}
