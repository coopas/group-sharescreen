//! O desenho da janela. Medidas do mockup aprovado: painéis com raio 22, botões de 40, linhas de 60.

use crate::{
    arte::{bicho, fundo},
    campo::Campo,
    cores::{self, Cores, degrade},
    atualizar::Versao,
    guardado::{self, Envio, PRONTAS, Recente, SomDaTela},
    janela::{Chamada, Dialogo, Janela, ORIGINAL, Pagina, SITE, Salas, Video, agora},
    perfil::Editando,
    sala::{Conexao, EU, PAUSA, Pausa, Pedido},
    sons::Som,
    temas::{self, canto, dura, estilo, letra},
};
use gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, BoxShadow, ClickEvent, Context, Decorations, Div, Entity, FontWeight,
    Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit, ParentElement, Pixels, Render, RenderImage, ResizeEdge,
    SharedString, Stateful, StatefulInteractiveElement, Styled, StyledImage, Window, canvas, div, hsla,
    img, point, prelude::FluentBuilder, px, relative, svg,
};
use motor::{links, proto::Pessoa, saude::{Lado, Saude}};
use std::{cell::Cell, rc::Rc, sync::Arc};

const LATERAL: f32 = 248.;
/// Só com os ícones.
const LATERAL_CURTA: f32 = 68.;
const COLUNA: f32 = 236.;

pub type Cx<'a> = Context<'a, Janela>;

/// Um ícone de aviso que se vê sobre qualquer etiqueta escura.
const MUDO_NO_VIDEO: Hsla = Hsla { h: 0.02, s: 1., l: 0.75, a: 1. };

pub fn suave(t: f32) -> f32 {
    1. - (1. - t).powi(5)
}

/// O desenho de um tema com código entra no lugar do de fábrica.
pub fn icone(nome: &'static str, cor: Hsla) -> gpui::Svg {
    let s = match crate::roteiro::icone(nome) {
        Some(b) => svg().data(&b),
        None => svg().path(nome),
    };
    s.size(px(19.)).flex_none().text_color(cor)
}

/// O nome de um botão que só mostra o ícone.
struct Dica(SharedString, Cores);

impl Render for Dica {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .ml(px(10.))
            .mt(px(14.))
            .px(px(10.))
            .py(px(6.))
            .rounded(canto(9.))
            .bg(self.1.tinta)
            .text_color(self.1.folha[0])
            .font_family(estilo(|e| e.fonte.clone()))
            .text_size(letra(13.))
            .child(self.0.clone())
    }
}

pub fn dica(t: impl Into<SharedString>, c: &Cores) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView + 'static {
    let (t, c) = (t.into(), *c);
    move |_, cx| gpui::AppContext::new(cx, |_| Dica(t.clone(), c)).into()
}

fn sombra(c: &Cores) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: c.sombra.opacity(estilo(|e| e.sombra).min(1.)),
        offset: point(px(0.), px(18. * estilo(|e| e.sombra))),
        blur_radius: px(44. * estilo(|e| e.sombra)),
        spread_radius: px(-20.),
        inset: false,
    }]
}

pub fn linha() -> Div {
    div().flex().items_center()
}

pub fn coluna() -> Div {
    div().flex().flex_col()
}

pub fn titulo(t: impl Into<SharedString>) -> Div {
    div().text_size(letra(20.)).font_weight(FontWeight::SEMIBOLD).child(t.into())
}

pub fn secao(t: impl Into<SharedString>, c: &Cores) -> Div {
    div().text_size(letra(12.)).font_weight(FontWeight::SEMIBOLD).text_color(c.fraca).child(t.into())
}

/// Botão cheio (uma ação por tela) ou claro.
pub fn botao(id: impl Into<gpui::ElementId>, rotulo: impl Into<SharedString>, cheio: bool, c: &Cores) -> Stateful<Div> {
    botao_vazio(id, cheio, c).child(rotulo.into())
}

fn botao_vazio(id: impl Into<gpui::ElementId>, cheio: bool, c: &Cores) -> Stateful<Div> {
    let (fundo, texto, passa) = if cheio {
        (c.destaque, c.no_destaque, c.destaque.opacity(0.88))
    } else {
        (c.cartao, c.tinta, c.destaque_leve)
    };
    linha()
        .id(id.into())
        .h(px(40.))
        .px(px(18.))
        .gap(px(8.))
        .justify_center()
        .flex_none()
        .rounded(canto(12.))
        .bg(fundo)
        .text_color(texto)
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .cursor_pointer()
        .when(!cheio, |d| d.border_1().border_color(c.borda))
        .hover(move |s| s.bg(passa))
        .active(|s| s.opacity(0.75))
}

pub fn botao_icone(id: impl Into<gpui::ElementId>, nome: &'static str, cor: Hsla, c: &Cores) -> Stateful<Div> {
    let passa = c.ficha;
    linha()
        .id(id.into())
        .size(px(34.))
        .flex_none()
        .justify_center()
        .rounded(canto(10.))
        .cursor_pointer()
        .hover(move |s| s.bg(passa))
        .active(|s| s.opacity(0.6))
        .child(icone(nome, cor))
}

fn chave(id: &'static str, ligada: bool, c: &Cores) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(42.))
        .h(px(24.))
        .p(px(3.))
        .flex_none()
        .rounded_full()
        .cursor_pointer()
        .bg(if ligada { c.destaque } else { c.borda })
        .child(
            div()
                .size(px(18.))
                .rounded_full()
                .bg(if ligada { c.no_destaque } else { c.cartao })
                .when(ligada, |d| d.ml(px(18.))),
        )
}

fn retrato(nome: &str, lado: f32, c: &Cores) -> Div {
    rosto_com(None, nome, lado, canto(lado * 0.33), c)
}

fn bicho_em(nome: &str, lado: f32, raio: Pixels, c: &Cores) -> Div {
    div()
        .size(px(lado))
        .flex_none()
        .p(px(lado * 0.07))
        .rounded(raio)
        .bg([c.destaque_leve, c.mata.opacity(0.26), c.noite.opacity(0.24)][fundo(nome)])
        .child(img(bicho(nome)).size_full().object_fit(ObjectFit::Contain))
}

/// A foto da pessoa; sem ela, o bicho do nome.
fn rosto(foto: Option<Arc<RenderImage>>, nome: &str, lado: f32, c: &Cores) -> Div {
    rosto_com(foto, nome, lado, canto(lado * 0.33), c)
}

pub fn rosto_com(foto: Option<Arc<RenderImage>>, nome: &str, lado: f32, raio: Pixels, c: &Cores) -> Div {
    let Some(f) = foto else { return bicho_em(nome, lado, raio, c) };
    div()
        .size(px(lado))
        .flex_none()
        .rounded(raio)
        .overflow_hidden()
        .bg(c.ficha)
        .child(img(f).size_full().rounded(raio).object_fit(ObjectFit::Cover))
}

/// Uma régua de arrastar, de 0 a 1.
pub fn regua(id: SharedString, v: f32, c: &Cores, cx: &mut Cx, muda: impl Fn(&mut Janela, f32, &mut Cx) + 'static) -> Stateful<Div> {
    let onde: Rc<Cell<Bounds<Pixels>>> = Rc::default();
    let (muda, mede) = (Rc::new(muda), onde.clone());
    let em = move |x: Pixels, onde: Bounds<Pixels>| ((x - onde.left()) / onde.size.width.max(px(1.))).clamp(0., 1.);
    let (m1, o1, m2, o2) = (muda.clone(), onde.clone(), muda, onde);
    linha()
        .id(id)
        .relative()
        .flex_1()
        .min_w_0()
        .h(px(28.))
        .cursor_pointer()
        .child(canvas(move |b, _, _| mede.set(b), |_, _, _, _| {}).absolute().size_full())
        .child(
            div()
                .w_full()
                .h(px(8.))
                .rounded_full()
                .bg(c.borda)
                .child(div().h_full().w(relative(v.clamp(0., 1.))).rounded_full().bg(c.destaque)),
        )
        .on_mouse_down(MouseButton::Left, cx.listener(move |j, e: &MouseDownEvent, _, cx| m1(j, em(e.position.x, o1.get()), cx)))
        .on_mouse_move(cx.listener(move |j, e: &MouseMoveEvent, _, cx| {
            if e.pressed_button == Some(MouseButton::Left) {
                m2(j, em(e.position.x, o2.get()), cx)
            }
        }))
}

pub fn caixa(campo: &Entity<Campo>, c: &Cores) -> Div {
    linha()
        .h(px(40.))
        .px(px(14.))
        .gap(px(10.))
        .rounded(canto(12.))
        .bg(c.campo)
        .border_1()
        .border_color(c.borda)
        .overflow_hidden()
        .child(div().flex_1().min_w_0().child(campo.clone()))
}

pub fn ha_quanto(quando: u64) -> String {
    match agora().saturating_sub(quando) {
        0..=119 => "Agora há pouco".into(),
        s @ 120..=3599 => format!("Há {} min", s / 60),
        s @ 3600..=86_399 => format!("Há {} h", s / 3600),
        s @ 86_400..=172_799 => {
            let _ = s;
            "Ontem".into()
        }
        s => format!("Há {} dias", s / 86_400),
    }
}

fn parece_sala(busca: &str) -> bool {
    busca.contains(['/', '.']) || busca.starts_with("priv-")
}

fn contar(n: usize, um: &str, muitos: &str) -> String {
    if n == 1 { format!("1 {um}") } else { format!("{n} {muitos}") }
}

impl Render for Janela {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = self.cores;
        let sem_moldura = matches!(window.window_decorations(), Decorations::Client { .. });
        let em_sala = self.pagina == Pagina::Chamada && self.ch.is_some();
        self.mostrando.clear();
        self.olhar_para_o_tema(sem_moldura, window, cx);
        let cheia = self.cheia && em_sala;
        // Em tela cheia só o vídeo importa: o tema fica de fora.
        let fundo_do_tema = if cheia { None } else { self.parte("fundo", None, window, cx) };
        let moldura = (sem_moldura && !cheia)
            .then(|| self.parte("moldura", None, window, cx).unwrap_or_else(|| self.moldura().into_any_element()));
        let tudo = if cheia { None } else { self.parte("tela", None, window, cx) };
        let corpo = match tudo {
            // O pé fica livre para a faixa do Go Live original.
            Some(t) => div().size_full().pb(px(68.)).child(div().size_full().relative().overflow_hidden().child(t)),
            None => self.corpo(sem_moldura, cheia, window, cx),
        };
        let mostrando = std::mem::take(&mut self.mostrando);
        self.a_vista(mostrando, cx);
        let recado = self.recado.clone().map(|r| match self.parte("recado", None, window, cx) {
            Some(e) => div().absolute().left_0().right_0().top(px(28.)).flex().justify_center().child(e).into_any_element(),
            None => recado(r, &c).into_any_element(),
        });
        div()
            .id("janela")
            .size_full()
            .flex()
            .flex_col()
            .relative()
            .track_focus(&self.foco)
            .bg(degrade(estilo(|e| e.angulo_fundo), c.fundo))
            .font_family(temas::FONTE)
            .text_size(px(14.))
            .text_color(c.tinta)
            .on_key_down(cx.listener(Self::tecla))
            .child(
                // Só o que está aqui dentro segue a fonte e o tamanho de texto do tema.
                coluna()
                    .size_full()
                    .relative()
                    .font_family(estilo(|e| e.fonte.clone()))
                    .text_size(letra(14.))
                    .children(self.imagem_do_tema.clone().filter(|_| !cheia).map(|i| {
                        div()
                            .absolute()
                            .inset_0()
                            .opacity(estilo(|e| e.imagem_opacidade))
                            .child(img(i).size_full().object_fit(ObjectFit::Cover))
                    }))
                    .children(fundo_do_tema.map(|f| div().absolute().inset_0().overflow_hidden().child(f)))
                    .children(moldura)
                    .children(self.faixa_do_erro(cx))
                    .child(div().flex_1().min_h_0().child(corpo))
                    .children(self.cartao_do_parceiro(cx))
                    .children(recado)
                    .children(self.dialogo(window, cx))
                    .children(self.pausa(window, cx)),
            )
            // Por último: nada fica na frente dela.
            .child(marca(cx))
            .when(sem_moldura && !cheia && !window.is_maximized(), |d| d.children(bordas()))
    }
}

impl Janela {
    /// A barra lateral e a página, do jeito do app.
    fn corpo(&mut self, sem_moldura: bool, cheia: bool, window: &mut Window, cx: &mut Cx) -> Div {
        let c = self.cores;
        let (nome, pagina) = match self.pagina {
            Pagina::Chamada if self.ch.is_some() => ("chamada", 2usize),
            Pagina::Ajustes => ("ajustes", 1),
            _ => ("inicio", 0),
        };
        let lateral = (!cheia).then(|| match self.parte("lateral", None, window, cx) {
            Some(l) => l,
            None => self.lateral(cx).into_any_element(),
        });
        let dentro = match self.parte(nome, None, window, cx) {
            Some(d) if !cheia => d,
            _ => self.pagina_do_app(nome, window, cx),
        };
        div()
            .size_full()
            .flex()
            .gap(px(12.))
            .when(!cheia, |d| d.px(px(16.)).pb(px(68.)).pt(px(if sem_moldura { 0. } else { 16. })))
            .children(lateral)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .when(!cheia, |d| d.rounded(canto(22.)).bg(degrade(estilo(|e| e.angulo_folha), c.folha)).shadow(sombra(&c)))
                    .child(
                        div().size_full().relative().child(dentro).with_animation(
                            ("pagina", pagina),
                            Animation::new(dura(240)).with_easing(suave),
                            |d, t| d.opacity(t).left(px((1. - t) * 22.)),
                        ),
                    ),
            )
    }

    fn pagina_do_app(&mut self, nome: &str, window: &mut Window, cx: &mut Cx) -> AnyElement {
        match nome {
            "chamada" => self.chamada(window, cx),
            "ajustes" if self.editor.is_some() => self.editor_de_tema(cx),
            "ajustes" => self.ajustes(cx),
            _ => self.inicio(cx),
        }
    }

    /// Um pedaço do app para o código de um tema colocar onde quiser.
    pub fn peca_do_app(&mut self, nome: &str, em_sala: bool, window: &mut Window, cx: &mut Cx) -> Option<AnyElement> {
        let c = self.cores;
        let busca = self.campos.busca.read(cx).texto();
        let parece = parece_sala(&busca);
        let cheia = |d: Div| d.size_full().into_any_element();
        Some(match nome {
            "moldura" => self.moldura().into_any_element(),
            "lateral" => self.lateral(cx).into_any_element(),
            "inicio" | "ajustes" => self.pagina_do_app(nome, window, cx),
            "entrada" => self.cartao_de_entrada(&busca, parece, cx).into_any_element(),
            "salas" => cheia(coluna().child(self.lista_de_salas(&busca, parece, cx))),
            "ultimas" => self.coluna_do_inicio(cx).into_any_element(),
            "pessoa" => self.cartao_da_pessoa(cx).into_any_element(),
            "versao" => self.cartao_da_versao(cx)?.into_any_element(),
            "recado" => recado(self.recado.clone()?, &c).into_any_element(),
            _ if !em_sala => return None,
            "chamada" => self.chamada(window, cx),
            "topo" => self.topo(cx).into_any_element(),
            "palco" => self.palco(window, cx),
            "controles" => self.controles(&c, self.ha_imagem(), cx).into_any_element(),
            "conversa" => self.conversa(cx).into_any_element(),
            "fechadas" => self.fechadas(cx)?.into_any_element(),
            "ouvintes" => {
                let nome = self.nome();
                let l = lugares(self.ch.as_ref()?, &nome, self.g.previa).into_iter().filter(|l| !l.imagem()).collect();
                self.faixa(l, cx).into_any_element()
            }
            _ => return None,
        })
    }

    /// O código do tema errou: diz onde, e dá a saída.
    fn faixa_do_erro(&self, cx: &mut Cx) -> Option<impl IntoElement + use<>> {
        let c = self.cores;
        let e = self.erro_do_tema()?;
        Some(
            linha()
                .flex_none()
                .mx(px(16.))
                .my(px(8.))
                .px(px(14.))
                .py(px(8.))
                .gap(px(10.))
                .rounded(canto(12.))
                .bg(c.folha[0].alpha(1.))
                .border_1()
                .border_color(c.perigo)
                .text_color(c.tinta)
                .child(div().flex_1().min_w_0().truncate().child(format!("O código do tema tem um erro: {e}")))
                .child(botao("tema-erro", "Copiar erros", false, &c).h(px(32.)).on_click(cx.listener(|j, _, _, cx| j.copiar_erros_do_tema(cx))))
                .child(botao("tema-volta", "Tirar o tema", false, &c).h(px(32.)).on_click(cx.listener(|j, _, _, cx| j.tema_padrao(cx)))),
        )
    }
}

/// A marca d'água que a licença do Go Live exige em toda modificação (components/ForkWatermark.tsx).
/// NÃO remova, esconda, altere nem enfraqueça: isso viola a licença do projeto.
fn marca(cx: &mut Cx) -> impl IntoElement {
    div().absolute().left_0().right_0().bottom(px(8.)).px(px(16.)).flex().justify_center().child(
        linha()
            .gap(px(12.))
            .px(px(16.))
            .py(px(10.))
            .rounded(px(12.))
            .bg(hsla(0., 0., 0., 0.8))
            .text_color(gpui::white())
            .text_size(px(16.))
            .child(img("marca-original.png").size(px(32.)).rounded(px(6.)))
            .child("Você está usando uma modificação do Go Live.")
            .child(
                div()
                    .id("original")
                    .font_weight(FontWeight::SEMIBOLD)
                    .underline()
                    .cursor_pointer()
                    .child("Ir para o Go Live original")
                    .on_click(cx.listener(|_, _, _, cx| crate::pacote::abrir(ORIGINAL, cx))),
            ),
    )
}

fn recado(r: SharedString, c: &Cores) -> impl IntoElement {
    div().absolute().left_0().right_0().top(px(28.)).flex().justify_center().child(
        div()
            .max_w(px(560.))
            .px(px(18.))
            .py(px(12.))
            .rounded(canto(14.))
            .bg(c.tinta)
            .text_color(c.folha[0])
            .shadow(sombra(c))
            .child(r.clone())
            .with_animation(
                SharedString::from(format!("recado-{r}")),
                Animation::new(dura(220)).with_easing(suave),
                |d, t| d.opacity(t).mt(px((t - 1.) * 16.)),
            ),
    )
}

/// Em sistema sem moldura própria (GNOME no Wayland), as pontas também redimensionam.
fn bordas() -> Vec<AnyElement> {
    let faixa = |e: ResizeEdge| {
        div().absolute().on_mouse_down(MouseButton::Left, move |_, window, _| window.start_window_resize(e))
    };
    vec![
        faixa(ResizeEdge::Left).left_0().top(px(8.)).bottom(px(8.)).w(px(5.)).cursor_ew_resize().into_any_element(),
        faixa(ResizeEdge::Right).right_0().top(px(8.)).bottom(px(8.)).w(px(5.)).cursor_ew_resize().into_any_element(),
        faixa(ResizeEdge::Bottom).bottom_0().left(px(8.)).right(px(8.)).h(px(5.)).cursor_ns_resize().into_any_element(),
        faixa(ResizeEdge::BottomRight).bottom_0().right_0().size(px(10.)).cursor_nwse_resize().into_any_element(),
        faixa(ResizeEdge::BottomLeft).bottom_0().left_0().size(px(10.)).cursor_nesw_resize().into_any_element(),
    ]
}

impl Janela {
    fn tecla(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Cx) {
        let k = &e.keystroke;
        let escrevendo = !self.foco.is_focused(window);
        match k.key.as_str() {
            "escape" => self.fechar(window, cx),
            "f11" if self.ch.is_some() => self.tela_cheia(window, cx),
            "b" if k.modifiers.secondary(cx) && !k.modifiers.shift && !k.modifiers.alt => self.trocar_lateral(cx),
            "m" if !escrevendo && self.dialogo.is_none() && !k.modifiers.modified() => self.trocar_mic(cx),
            _ => {}
        }
    }

    fn moldura(&self) -> impl IntoElement {
        let c = self.cores;
        linha()
            .h(px(40.))
            .px(px(16.))
            .flex_none()
            .child(
                div()
                    .id("arrastar")
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .text_color(c.fraca)
                    .child("Go Live Rust")
                    .on_mouse_down(MouseButton::Left, |e, window, _| {
                        if e.click_count == 2 { window.zoom_window() } else { window.start_window_move() }
                    }),
            )
            .child(botao_icone("min", "minimizar", c.suave, &c).on_click(|_, w, _| w.minimize_window()))
            .child(botao_icone("max", "maximizar", c.suave, &c).on_click(|_, w, _| w.zoom_window()))
            .child(botao_icone("fim", "fechar", c.suave, &c).on_click(|_, w, _| w.remove_window()))
    }

    // --- lateral ---

    fn largura_da_lateral(&self) -> f32 {
        if self.g.lateral_curta { LATERAL_CURTA } else { LATERAL }
    }

    fn lateral(&self, cx: &mut Cx) -> impl IntoElement {
        let c = self.cores;
        let curta = self.g.lateral_curta;
        let item = |id: &'static str, icon: &'static str, nome: &'static str, aqui: bool| {
            let passa = c.ficha;
            linha()
                .id(id)
                .h(px(40.))
                .gap(px(12.))
                .flex_none()
                .rounded(canto(12.))
                .text_size(letra(15.))
                .cursor_pointer()
                .map(|d| if curta { d.justify_center().tooltip(dica(nome, &c)) } else { d.px(px(10.)) })
                .map(|d| {
                    if aqui {
                        d.bg(c.destaque_leve).text_color(c.destaque_texto).font_weight(FontWeight::SEMIBOLD)
                    } else {
                        d.text_color(c.suave).hover(move |s| s.bg(passa))
                    }
                })
                .child(icone(icon, c.destaque_texto))
                .when(!curta, |d| d.child(nome))
        };
        // Curta, um traço fica no lugar do nome da seção.
        let cabeca = |nome: &'static str| {
            if curta {
                div().h(px(1.)).mx(px(8.)).my(px(9.)).flex_none().bg(c.linha)
            } else {
                secao(nome, &c).px(px(10.)).pb(px(4.))
            }
        };
        let aqui = self.pagina;
        let livres: Vec<_> = self.g.favoritas.clone();
        // No início elas já estão na coluna da direita.
        let recentes: Vec<Recente> = if aqui == Pagina::Inicio {
            vec![]
        } else {
            self.g.recentes.iter().filter(|r| !livres.contains(&r.sala)).take(8).cloned().collect()
        };
        let (abre, atalho) = if curta { ("lateral-abre", "Abrir a barra · Ctrl+B") } else { ("lateral-fecha", "Encolher a barra · Ctrl+B") };
        let encolhe = botao_icone("encolher", abre, c.suave, &c)
            .tooltip(dica(atalho, &c))
            .on_click(cx.listener(|j, _, _, cx| j.trocar_lateral(cx)));
        let logo = linha()
            .size(px(34.))
            .flex_none()
            .justify_center()
            .rounded(canto(11.))
            .bg(c.destaque)
            .child(icone("tela", c.no_destaque));
        coluna()
            .w(px(self.largura_da_lateral()))
            .flex_none()
            .h_full()
            .p(px(12.))
            .gap(px(2.))
            .rounded(canto(22.))
            .bg(degrade(estilo(|e| e.angulo_painel), c.painel))
            .shadow(sombra(&c))
            .child(if curta {
                coluna().items_center().gap(px(6.)).pt(px(7.)).mb(px(6.)).flex_none().child(logo).child(encolhe)
            } else {
                linha()
                    .h(px(48.))
                    .pl(px(5.))
                    .mb(px(6.))
                    .gap(px(12.))
                    .flex_none()
                    .text_size(letra(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(logo)
                    .child(div().flex_1().min_w_0().truncate().child("Go Live Rust"))
                    .child(encolhe)
            })
            .child(
                item("nav-inicio", "inicio", "Início", aqui == Pagina::Inicio)
                    .on_click(cx.listener(|j, _, _, cx| j.ir(Pagina::Inicio, cx))),
            )
            .child(
                item("nav-ajustes", "ajustes", "Ajustes", aqui == Pagina::Ajustes)
                    .on_click(cx.listener(|j, _, _, cx| j.ir(Pagina::Ajustes, cx))),
            )
            .child(
                item("nav-pro", "pro", "Go Live Pro", false)
                    .on_click(cx.listener(|_, _, _, cx| crate::pacote::abrir(&format!("{SITE}/pro"), cx))),
            )
            .children(self.ch.as_ref().map(|ch| {
                let sala = links::nome_da_sala(&ch.sala).to_owned();
                let quantos = (ch.pessoas.len() + 1).to_string();
                coluna().mt(px(if curta { 0. } else { 12. })).gap(px(2.)).flex_none().child(cabeca("Em chamada")).child(
                    linha()
                        .id("voltar")
                        .h(px(44.))
                        .gap(px(if curta { 6. } else { 10. }))
                        .rounded(canto(12.))
                        .bg(c.destaque_leve)
                        .cursor_pointer()
                        .map(|d| if curta { d.justify_center().tooltip(dica(sala.clone(), &c)) } else { d.px(px(10.)) })
                        .child(div().size(px(8.)).flex_none().rounded_full().bg(c.ok))
                        .when(!curta, |d| {
                            d.child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(c.destaque_texto)
                                    .child(sala),
                            )
                        })
                        .child(div().text_color(c.destaque_texto).child(quantos))
                        .on_click(cx.listener(|j, _, _, cx| j.ir(Pagina::Chamada, cx))),
                )
            }))
            .child(
                coluna()
                    .id("listas")
                    .flex_1()
                    .min_h_0()
                    .mt(px(if curta { 0. } else { 12. }))
                    .overflow_y_scroll()
                    .when(!curta || !livres.is_empty(), |d| d.child(cabeca("Favoritas")))
                    .when(livres.is_empty() && !curta, |d| {
                        d.child(
                            div()
                                .px(px(10.))
                                .pb(px(8.))
                                .text_size(letra(13.))
                                .text_color(c.fraca)
                                .child("Toque na estrela de uma sala para ela ficar aqui."),
                        )
                    })
                    .children(livres.into_iter().enumerate().map(|(i, s)| self.atalho(("fav", i), s, true, cx)))
                    .when(!recentes.is_empty(), |d| d.child(cabeca("Recentes").when(!curta, |d| d.pt(px(14.)))))
                    .children(
                        recentes.into_iter().enumerate().map(|(i, r)| self.atalho(("rec", i), r.sala, false, cx)),
                    ),
            )
            .children(self.cartao_da_versao(cx))
            .child(self.cartao_da_pessoa(cx))
            .with_animation(
                ("lateral", curta as usize),
                Animation::new(dura(200)).with_easing(suave),
                |d, t| d.opacity(0.35 + 0.65 * t),
            )
    }

    /// Só aparece com uma versão nova pronta.
    fn cartao_da_versao(&self, cx: &mut Cx) -> Option<impl IntoElement + use<>> {
        let c = self.cores;
        let (v, acao) = match &self.versao {
            Versao::Pronta(v) => (v, self.acao_de_atualizar()),
            Versao::AMao(v) => (v, "Baixar"),
            _ => return None,
        };
        let curta = self.g.lateral_curta;
        let nome = format!("Versão {v}");
        Some(
            linha()
                .id("versao-nova")
                .p(px(10.))
                .gap(px(10.))
                .mt(px(8.))
                .flex_none()
                .rounded(canto(16.))
                .bg(c.destaque_leve)
                .cursor_pointer()
                .when(curta, |d| d.justify_center().tooltip(dica(format!("{nome}: {}", acao.to_lowercase()), &c)))
                .child(icone("baixar", c.destaque_texto))
                .when(!curta, |d| {
                    d.child(
                        coluna()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(nome))
                            .child(div().text_size(letra(12.)).text_color(c.destaque_texto).child(acao)),
                    )
                })
                .on_click(cx.listener(|j, _, _, cx| j.atualizar_agora(cx))),
        )
    }

    fn atalho(&self, id: (&'static str, usize), sala: String, fav: bool, cx: &mut Cx) -> impl IntoElement + use<> {
        let c = self.cores;
        let passa = c.ficha;
        let (s1, s2) = (sala.clone(), sala.clone());
        let curta = self.g.lateral_curta;
        let nome = links::nome_da_sala(&sala).to_owned();
        linha()
            .id(id)
            .h(px(42.))
            .map(|d| if curta { d.justify_center().tooltip(dica(nome.clone(), &c)) } else { d.px(px(10.)) })
            .gap(px(10.))
            .flex_none()
            .rounded(canto(12.))
            .cursor_pointer()
            .hover(move |s| s.bg(passa))
            .child(retrato(&sala, 28., &c))
            .when(!curta, |d| {
                d.child(div().flex_1().min_w_0().truncate().text_color(c.suave).child(nome)).child(
                    div()
                        .id((id.0, id.1 + 1000))
                        .child(icone(
                            if fav { "estrela-cheia" } else { "estrela" },
                            if fav { c.destaque_texto } else { c.fraca },
                        ))
                        .on_click(cx.listener(move |j, _, _, cx| {
                            cx.stop_propagation();
                            j.favoritar(&s1, cx)
                        })),
                )
            })
            .on_click(cx.listener(move |j, _, _, cx| j.entrar_ou_voltar(s2.clone(), cx)))
    }

    pub fn entrar_ou_voltar(&mut self, sala: String, cx: &mut Cx) {
        if self.ch.as_ref().is_some_and(|c| c.sala == sala) {
            return self.ir(Pagina::Chamada, cx);
        }
        self.som(Som::Toque);
        self.entrar(sala, false, cx);
    }

    fn cartao_da_pessoa(&self, cx: &mut Cx) -> impl IntoElement {
        let c = self.cores;
        let nome = self.nome();
        let (escuro, tem) = (self.escuro, !nome.is_empty());
        let tema = botao_icone("tema", if escuro { "sol" } else { "lua" }, c.suave, &c)
            .on_click(cx.listener(move |j, _, _, cx| j.trocar_tema(!escuro, cx)));
        if self.g.lateral_curta {
            let rotulo = if tem { nome.clone() } else { "Escolha um nome".into() };
            return coluna().items_center().gap(px(6.)).mt(px(8.)).flex_none().child(tema).child(
                div()
                    .id("eu")
                    .cursor_pointer()
                    .tooltip(dica(rotulo, &c))
                    .child(rosto(self.minha_foto(), &nome, 40., &c))
                    .on_click(cx.listener(|j, _, _, cx| j.ir(Pagina::Ajustes, cx))),
            );
        }
        linha()
            .h(px(54.))
            .px(px(8.))
            .gap(px(10.))
            .mt(px(8.))
            .flex_none()
            .rounded(canto(16.))
            .bg(c.ficha)
            .child(rosto(self.minha_foto(), &nome, 36., &c))
            .child(
                coluna()
                    .id("eu")
                    .flex_1()
                    .min_w_0()
                    .cursor_pointer()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(if tem { nome } else { "Escolha um nome".into() }),
                    )
                    .child(
                        div()
                            .text_size(letra(12.))
                            .text_color(c.fraca)
                            .child(if self.conta.is_some() { "Conta Go Live" } else { "Convidado" }),
                    )
                    .on_click(cx.listener(|j, _, _, cx| j.ir(Pagina::Ajustes, cx))),
            )
            .child(tema)
    }

    // --- início ---

    fn inicio(&self, cx: &mut Cx) -> AnyElement {
        let busca = self.campos.busca.read(cx).texto();
        let parece_sala = parece_sala(&busca);
        linha()
            .size_full()
            .items_start()
            .child(
                coluna()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(self.cartao_de_entrada(&busca, parece_sala, cx))
                    .child(self.lista_de_salas(&busca, parece_sala, cx)),
            )
            .child(self.coluna_do_inicio(cx))
            .into_any_element()
    }

    /// Entrar em uma sala ou começar a sua: o que se vem fazer aqui, no maior lugar da tela.
    fn cartao_de_entrada(&self, busca: &str, parece_sala: bool, cx: &mut Cx) -> impl IntoElement + use<> {
        let c = self.cores;
        let publica = self.g.publica;
        let nome = self.campos.sala.read(cx).texto();
        let codigo = match (publica, links::sala_publica(&nome)) {
            (true, s) if s.is_empty() => "nome-da-sala".into(),
            (true, s) => s,
            (false, _) => format!("{}000000", links::sala_privada(&nome)),
        };
        let grande = |campo, desenho| {
            caixa(campo, &c).flex_1().min_w_0().h(px(52.)).rounded(canto(15.)).text_size(letra(17.)).child(icone(desenho, c.fraca))
        };
        let lado = |id: &'static str, desenho, rotulo: &'static str, esta: bool, cx: &mut Cx| {
            linha()
                .id(id)
                .h(px(38.))
                .px(px(11.))
                .gap(px(6.))
                .rounded(canto(11.))
                .cursor_pointer()
                .font_weight(FontWeight::MEDIUM)
                .text_color(if esta { c.destaque_texto } else { c.suave })
                .when(esta, |d| d.bg(c.cartao).border_1().border_color(c.borda))
                .child(icone(desenho, if esta { c.destaque_texto } else { c.suave }))
                .child(rotulo)
                .on_click(cx.listener(move |j, _, _, cx| j.trocar_tipo(id == "publica", cx)))
        };
        coluna()
            .m(px(14.))
            .p(px(18.))
            .gap(px(12.))
            .flex_none()
            .rounded(canto(20.))
            .bg(c.cartao)
            .border_1()
            .border_color(c.borda)
            .shadow(sombra(&c))
            .child({
                let mic = self.g.mic_ao_entrar;
                linha().flex_wrap().justify_between().gap(px(10.)).child(titulo("Entrar em uma sala")).child(
                    linha()
                        .id("mic-entrar")
                        .h(px(38.))
                        .px(px(12.))
                        .gap(px(7.))
                        .flex_none()
                        .rounded(canto(12.))
                        .cursor_pointer()
                        .font_weight(FontWeight::MEDIUM)
                        .bg(if mic { c.destaque_leve } else { c.ficha })
                        .text_color(if mic { c.destaque_texto } else { c.suave })
                        .child(icone(if mic { "mic" } else { "mic-mudo" }, if mic { c.destaque_texto } else { c.suave }))
                        .child(if mic { "Microfone ligado" } else { "Microfone desligado" })
                        .on_click(cx.listener(|j, _, _, cx| j.trocar_mic_ao_entrar(cx))),
                )
            })
            .child(
                linha()
                    .gap(px(10.))
                    .child(grande(&self.campos.busca, if parece_sala || busca.is_empty() { "elo" } else { "busca" }))
                    .child(
                        botao("entrar", "Entrar", true, &c)
                            .h(px(52.))
                            .w(px(116.))
                            .rounded(canto(15.))
                            .text_size(letra(16.))
                            .on_click(cx.listener(|j, _, w, cx| j.entrar_do_campo(w, cx))),
                    ),
            )
            .child(div().h(px(1.)).my(px(4.)).bg(c.linha))
            .child(
                linha().justify_between().gap(px(10.)).child(titulo("Começar a sua")).child(
                    linha()
                        .p(px(3.))
                        .gap(px(2.))
                        .flex_none()
                        .rounded(canto(14.))
                        .bg(c.ficha)
                        .child(lado("privada", "cadeado", "Privada", !publica, cx))
                        .child(lado("publica", "globo", "Pública", publica, cx)),
                ),
            )
            .child(
                linha()
                    .gap(px(10.))
                    .child(grande(&self.campos.sala, if publica { "globo" } else { "cadeado" }))
                    .child(
                        botao("comecar", "Começar", false, &c)
                            .h(px(52.))
                            .w(px(116.))
                            .rounded(canto(15.))
                            .text_size(letra(16.))
                            .bg(c.destaque_leve)
                            .text_color(c.destaque_texto)
                            .on_click(cx.listener(|j, _, w, cx| j.criar_sala(w, cx))),
                    ),
            )
            .child(
                coluna()
                    .gap(px(2.))
                    .text_size(letra(13.))
                    .text_color(c.fraca)
                    .child(if publica {
                        "Aparece na lista do Go Live: qualquer pessoa pode entrar."
                    } else {
                        "Só entra quem tiver o link. O número no fim é sorteado."
                    })
                    .child(div().truncate().text_color(c.suave).child(format!("golive.nemtudo.me/watch/{codigo}"))),
            )
    }

    fn lista_de_salas(&self, busca: &str, parece_sala: bool, cx: &mut Cx) -> impl IntoElement {
        let c = self.cores;
        let vazio = |t: &'static str, x: &'static str| {
            coluna()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .p(px(24.))
                .child(img("capivara.png").size(px(120.)))
                .child(titulo(t))
                .child(div().max_w(px(380.)).text_center().text_color(c.fraca).child(x))
                .into_any_element()
        };
        let salas = match &self.salas {
            Salas::Buscando => return vazio("Procurando salas", "Um instante."),
            Salas::SemConexao => {
                return vazio("Sem resposta do Go Live", "Confira sua internet. A lista tenta de novo sozinha.");
            }
            Salas::Prontas(s) => s,
        };
        let procura = busca.to_lowercase();
        let passa: Vec<_> = salas
            .iter()
            .filter(|s| {
                parece_sala
                    || s.codigo.to_lowercase().contains(&procura)
                    || s.descricao.to_lowercase().contains(&procura)
            })
            .cloned()
            .collect();
        if passa.is_empty() {
            return if salas.is_empty() {
                vazio("Nenhuma sala pública aberta", "Crie uma sala e mande o link para seus amigos.")
            } else {
                vazio("Nada com esse nome", "Se for o código de uma sala privada, aperte Entrar.")
            };
        }
        let quantas = contar(passa.len(), "sala aberta agora", "salas abertas agora");
        coluna()
            .id("salas")
            .flex_1()
            .min_h_0()
            .px(px(14.))
            .overflow_y_scroll()
            .child(secao(quantas, &c).pt(px(16.)).pb(px(8.)))
            .children(passa.into_iter().enumerate().map(|(i, s)| {
                let fav = self.g.favoritas.contains(&s.codigo);
                let passa = c.ficha;
                let (s1, s2, s3) = (s.codigo.clone(), s.codigo.clone(), s.codigo.clone());
                let mut resumo = contar(s.pessoas as usize, "pessoa", "pessoas");
                if s.telas > 0 {
                    resumo += &format!(" · {}", contar(s.telas as usize, "tela", "telas"));
                }
                if !s.descricao.is_empty() {
                    resumo = format!("{resumo} · {}", s.descricao);
                }
                linha()
                    .id(("sala", i))
                    .min_h(px(60.))
                    .px(px(8.))
                    .gap(px(12.))
                    .border_t_1()
                    .border_color(c.linha)
                    .cursor_pointer()
                    .hover(move |x| x.bg(passa))
                    .child(retrato(&s.codigo, 42., &c))
                    .child(
                        coluna()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div().truncate().text_size(letra(16.)).font_weight(FontWeight::MEDIUM).child(s.codigo),
                            )
                            .child(div().truncate().text_size(letra(13.)).text_color(c.fraca).child(resumo)),
                    )
                    .child(
                        botao_icone(
                            ("sala-fav", i),
                            if fav { "estrela-cheia" } else { "estrela" },
                            if fav { c.destaque_texto } else { c.fraca },
                            &c,
                        )
                        .on_click(cx.listener(move |j, _, _, cx| {
                            cx.stop_propagation();
                            j.favoritar(&s1, cx)
                        })),
                    )
                    .child(
                        botao(("sala-entra", i), "Entrar", false, &c)
                            .h(px(34.))
                            .bg(c.destaque_leve)
                            .text_color(c.destaque_texto)
                            .on_click(cx.listener(move |j, _, _, cx| {
                                cx.stop_propagation();
                                j.entrar_ou_voltar(s2.clone(), cx)
                            })),
                    )
                    .on_click(cx.listener(move |j, _, _, cx| j.entrar_ou_voltar(s3.clone(), cx)))
            }))
            .into_any_element()
    }

    fn coluna_do_inicio(&self, cx: &mut Cx) -> impl IntoElement {
        let c = self.cores;
        let ultimas: Vec<Recente> = self.g.recentes.iter().take(7).cloned().collect();
        coluna()
            .w(px(COLUNA + 24.))
            .flex_none()
            .h_full()
            .p(px(14.))
            .gap(px(8.))
            .border_l_1()
            .border_color(c.linha)
            .child(
                botao_vazio("mostrar", true, &c)
                    .h(px(44.))
                    .child(icone("tela", c.no_destaque))
                    .child("Mostrar minha tela")
                    .on_click(cx.listener(|j, _, _, cx| j.nova_sala(true, cx))),
            )
            .child(
                botao_vazio("nova", false, &c)
                    .child(icone("mais", c.destaque_texto))
                    .child("Sala rápida")
                    .on_click(cx.listener(|j, _, _, cx| j.nova_sala(false, cx))),
            )
            .child(
                linha()
                    .pt(px(16.))
                    .justify_between()
                    .child(div().text_size(letra(16.)).font_weight(FontWeight::SEMIBOLD).child("Últimas chamadas"))
                    .when(!ultimas.is_empty(), |d| {
                        d.child(
                            div()
                                .id("limpar")
                                .px(px(6.))
                                .cursor_pointer()
                                .text_size(letra(13.))
                                .text_color(c.destaque_texto)
                                .child("Limpar")
                                .on_click(cx.listener(|j, _, _, cx| j.esquecer(None, cx))),
                        )
                    }),
            )
            .when(ultimas.is_empty(), |d| {
                d.child(div().text_color(c.fraca).child(if self.g.lembrar_salas {
                    "As salas em que você entrar aparecem aqui, para voltar com um toque."
                } else {
                    "Você pediu para não guardar as salas. Dá para mudar em Ajustes."
                }))
            })
            .children(ultimas.into_iter().enumerate().map(|(i, r)| {
                let passa = c.ficha;
                let (sala, esquece) = (r.sala.clone(), r.sala.clone());
                let grupo = SharedString::from(format!("ultima-{i}"));
                linha()
                    .id(("ultima", i))
                    .group(grupo.clone())
                    .h(px(50.))
                    .px(px(6.))
                    .gap(px(10.))
                    .rounded(canto(12.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(passa))
                    .child(retrato(&r.sala, 34., &c))
                    .child(
                        coluna()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(links::nome_da_sala(&r.sala).to_owned()),
                            )
                            .child(div().text_size(letra(12.)).text_color(c.fraca).child(ha_quanto(r.quando))),
                    )
                    .child(
                        botao_icone(("esquece", i), "fechar", c.fraca, &c)
                            .invisible()
                            .group_hover(grupo, |s| s.visible())
                            .tooltip(dica("Esquecer esta sala", &c))
                            .on_click(cx.listener(move |j, _, _, cx| {
                                cx.stop_propagation();
                                j.esquecer(Some(&esquece), cx)
                            })),
                    )
                    .on_click(cx.listener(move |j, _, _, cx| j.entrar_ou_voltar(sala.clone(), cx)))
            }))
    }

    // --- ajustes ---

    fn ajustes(&self, cx: &mut Cx) -> AnyElement {
        let c = self.cores;
        let bloco = |t: &'static str| {
            coluna()
                .gap(px(12.))
                .p(px(18.))
                .rounded(canto(16.))
                .bg(c.cartao)
                .border_1()
                .border_color(c.borda)
                .child(div().text_size(letra(16.)).font_weight(FontWeight::SEMIBOLD).child(t))
        };
        let opcao = |nome: &'static str, detalhe: &'static str, chave: Stateful<Div>| {
            linha()
                .gap(px(16.))
                .child(
                    coluna()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(FontWeight::MEDIUM).child(nome))
                        .child(div().text_size(letra(13.)).text_color(c.fraca).child(detalhe)),
                )
                .child(chave)
        };
        let conta = match &self.conta {
            Some(conta) => linha()
                .gap(px(12.))
                .child(rosto(self.minha_foto(), &conta.nome, 42., &c))
                .child(
                    coluna()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(conta.nome.clone()))
                        .child(div().text_size(letra(13.)).text_color(c.fraca).child("Seu nome nas salas vem da conta.")),
                )
                .child(
                    botao("editar-perfil", "Editar perfil", true, &c)
                        .on_click(cx.listener(|j, _, _, cx| j.editar_perfil(cx))),
                )
                .child(
                    botao("sair-conta", "Sair da conta", false, &c)
                        .on_click(cx.listener(|j, _, _, cx| j.sair_da_conta(cx))),
                ),
            None => coluna()
                .gap(px(12.))
                .child(
                    linha().gap(px(10.)).child(caixa(&self.campos.nome, &c).flex_1()).child(
                        botao("salvar-nome", "Salvar nome", false, &c).on_click(cx.listener(|j, _, _, cx| {
                            j.confirmar_nome(cx);
                            j.recado("Nome salvo.", cx);
                        })),
                    ),
                )
                .child(
                    linha()
                        .gap(px(12.))
                        .child(div().flex_1().min_w_0().text_color(c.fraca).child(
                            "Convidado tem tempo limitado para mostrar a tela. Com a conta do Go Live, vale o seu plano.",
                        ))
                        .child(
                            botao("entrar-conta", "Entrar na conta", true, &c)
                                .on_click(cx.listener(|j, _, _, cx| j.abrir_conta(cx))),
                        ),
                ),
        };
        coluna()
            .id("ajustes")
            .size_full()
            .overflow_y_scroll()
            .p(px(24.))
            .gap(px(16.))
            .child(titulo("Ajustes"))
            .child(bloco("Você").child(conta))
            .child(
                bloco("Aparência")
                    .child(self.modos(cx))
                    .child(self.paletas(cx))
                    .child(self.temas_da_pessoa(cx)),
            )
            .child(
                bloco("Som")
                    .child(opcao(
                        "Sons da interface",
                        "Toques curtos ao entrar, sair, ligar o microfone e receber mensagem.",
                        chave("ch-sons", self.g.sons, &c).on_click(cx.listener(|j, _, _, cx| {
                            j.g.sons = !j.g.sons;
                            j.gravar();
                            j.som(Som::Liga);
                            cx.notify();
                        })),
                    ))
                    .child(opcao(
                        "Entrar com o microfone ligado",
                        "Desligado, você entra só ouvindo.",
                        chave("ch-mic", self.g.mic_ao_entrar, &c).on_click(cx.listener(|j, _, _, cx| j.trocar_mic_ao_entrar(cx))),
                    )),
            )
            // Só aparece para quem tem, como no site.
            .when(self.tem(crate::guardado::PRO_SERVIDOR), |d| {
                d.child(bloco("Conexão").child(opcao(
                    "Passar sempre pelo servidor do Go Live",
                    "Em vez da conexão direta. Os outros não veem o seu IP, mas pode ter mais atraso e menos qualidade. \
                     Vale a partir da próxima chamada.",
                    chave("ch-servidor", self.g.pelo_servidor, &c).on_click(cx.listener(|j, _, _, cx| j.trocar_pelo_servidor(cx))),
                )))
            })
            .child(
                bloco("Privacidade").child(opcao(
                    "Lembrar das salas em que entrei",
                    "Ficam só neste computador. Desligar apaga a lista de agora. As favoritas continuam.",
                    chave("ch-lembrar", self.g.lembrar_salas, &c).on_click(cx.listener(|j, _, _, cx| j.trocar_lembrar(cx))),
                )),
            )
            .child(
                bloco("Abrir e fechar")
                    .child(opcao(
                        "Continuar aberto ao fechar a janela",
                        "O app fica no ícone perto do relógio, sem sair da chamada. O botão direito nele fecha de vez.",
                        chave("ch-fundo", self.g.fundo, &c).on_click(cx.listener(|j, _, _, cx| j.trocar_fundo(cx))),
                    ))
                    .child(opcao(
                        "Abrir com o computador",
                        "Começa quieto, só com o ícone.",
                        chave("ch-partida", self.partida, &c).on_click(cx.listener(|j, _, _, cx| j.trocar_partida(cx))),
                    ))
            )
            .child(
                bloco("Sobre")
                    .child(div().text_color(c.fraca).child(
                        "Go Live Rust é um aplicativo não oficial, feito por fãs, que usa o servidor do Go Live. \
                         O projeto original e a marca são de quem criou o Go Live.",
                    ))
                    .child(
                        linha()
                            .gap(px(10.))
                            .child(botao("codigo", "Ver o código", false, &c).on_click(
                                cx.listener(|_, _, _, cx| crate::pacote::abrir("https://github.com/coopas/group-sharescreen", cx)),
                            ))
                            .child(
                                div()
                                    .text_color(c.fraca)
                                    .child(concat!("Versão ", env!("CARGO_PKG_VERSION"))),
                            )
                            .child(div().flex_1())
                            .when(self.jeito.is_some(), |d| {
                                let (texto, botao_) = match &self.versao {
                                    Versao::Atual => (String::new(), Some("Procurar versão nova")),
                                    Versao::Procurando => ("Procurando".into(), None),
                                    Versao::Baixando(v) => (format!("Baixando a versão {v}"), None),
                                    Versao::Pronta(v) => (format!("Versão {v} pronta"), Some(self.acao_de_atualizar())),
                                    Versao::AMao(v) => (format!("Saiu a versão {v}"), Some("Baixar")),
                                    Versao::Falhou => ("Não consegui procurar agora".into(), Some("Tentar de novo")),
                                };
                                d.child(div().text_color(c.fraca).child(texto)).children(botao_.map(|b| {
                                    botao("versao", b, false, &c).on_click(cx.listener(|j, _, _, cx| match j.versao {
                                        Versao::Pronta(_) | Versao::AMao(_) => j.atualizar_agora(cx),
                                        _ => j.procurar_versao(cx),
                                    }))
                                }))
                            }),
                    )
                    .when(self.jeito.is_some(), |d| {
                        d.child(opcao(
                            "Atualizar sozinho",
                            "Baixa a versão nova fora das chamadas e troca quando o app fecha ou está só na bandeja.",
                            chave("ch-atualizar", self.g.atualizar, &c)
                                .on_click(cx.listener(|j, _, _, cx| j.trocar_atualizar(cx))),
                        ))
                    }),
            )
            .into_any_element()
    }

    fn modos(&self, cx: &mut Cx) -> impl IntoElement {
        let c = self.cores;
        let agora = self.g.escuro;
        linha().gap(px(8.)).children([("Como o sistema", None), ("Claro", Some(false)), ("Escuro", Some(true))].map(
            |(nome, v)| {
                botao(nome, nome, agora == v && self.g.tema.is_none(), &c).on_click(cx.listener(move |j, _, w, cx| match v {
                    Some(e) => j.trocar_tema(e, cx),
                    None => {
                        let e = matches!(
                            w.appearance(),
                            gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark
                        );
                        j.trocar_tema(e, cx);
                        j.g.escuro = None;
                        j.gravar();
                    }
                }))
            },
        ))
    }

    fn paletas(&self, cx: &mut Cx) -> impl IntoElement {
        let c = self.cores;
        let escuro = self.escuro;
        // Com um tema da pessoa, nenhuma paleta de fábrica está em uso.
        let atual = if self.g.tema.is_some() { usize::MAX } else if escuro { self.g.escura } else { self.g.clara };
        div().flex().flex_wrap().gap(px(10.)).children((0..cores::QUANTAS).map(|i| {
            let p = cores::paleta(escuro, i);
            coluna()
                .id(("paleta", i))
                .w(px(112.))
                .gap(px(6.))
                .cursor_pointer()
                .child(amostra(&p, i == atual, &c))
                .child(
                    div()
                        .text_center()
                        .text_size(letra(13.))
                        .when(i == atual, |d| d.font_weight(FontWeight::SEMIBOLD))
                        .child(cores::nome(escuro, i)),
                )
                .on_click(cx.listener(move |j, _, _, cx| {
                    j.som(Som::Toque);
                    j.trocar_paleta(escuro, i, cx)
                }))
        }))
    }
}

/// Uma janela em miniatura com as cores de um tema.
pub fn amostra(p: &Cores, aqui: bool, c: &Cores) -> Div {
    linha()
        .h(px(64.))
        .p(px(8.))
        .gap(px(6.))
        .items_start()
        .rounded(canto(14.))
        .border_2()
        .border_color(if aqui { c.destaque } else { c.borda })
        .bg(degrade(180., p.fundo))
        .child(div().w(px(18.)).h_full().rounded(canto(6.)).bg(p.painel[0]))
        .child(
            coluna()
                .flex_1()
                .h_full()
                .p(px(6.))
                .gap(px(5.))
                .rounded(canto(6.))
                .bg(p.folha[0])
                .child(div().h(px(5.)).w(relative(0.7)).rounded_full().bg(p.tinta))
                .child(div().h(px(5.)).w(relative(0.5)).rounded_full().bg(p.fraca))
                .child(div().h(px(9.)).w(relative(0.45)).rounded(canto(3.)).bg(p.destaque)),
        )
}

// --- chamada ---

/// Um lugar na sala: a tela ou a câmera de alguém, ou a própria pessoa.
#[derive(Clone)]
pub struct Lugar {
    pub id: String,
    pub canal: &'static str,
    pub nome: String,
    foto: Option<String>,
    pub mic: bool,
    pub fala: bool,
    pub eu: bool,
}

impl Lugar {
    pub fn imagem(&self) -> bool {
        self.canal != "mic"
    }

    /// Mostra a pessoa, e não algo que ela está passando.
    fn rosto(&self) -> bool {
        matches!(self.canal, "mic" | "camera")
    }

    /// De qual canal vem o som deste quadro. Câmera extra não tem som.
    pub fn som(&self) -> Option<&'static str> {
        match self.canal {
            "mic" | "camera" => Some("mic"),
            c if c.starts_with("camera") => None,
            c => Some(c),
        }
    }

    pub fn rotulo(&self) -> String {
        if self.eu {
            return if self.canal == "screen" { "Sua tela" } else { "Você" }.into();
        }
        match nome_do_canal(self.canal) {
            Some(n) => format!("{n} de {}", self.nome),
            None => self.nome.clone(),
        }
    }
}

/// "Tela 2", "Câmera 3", "Arquivo". Vazio para a própria pessoa.
pub fn nome_do_canal(canal: &str) -> Option<String> {
    let n = canal.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    let nome = match canal.trim_end_matches(|c: char| c.is_ascii_digit()) {
        "screen" => "Tela",
        "camera" if !n.is_empty() => "Câmera",
        "file" => "Arquivo",
        _ => return None,
    };
    Some(if n.is_empty() || canal == "file1" { nome.into() } else { format!("{nome} {n}") })
}

/// Quantas colunas deixam os quadros maiores nesta área.
fn colunas_para(n: usize, largura: f32, altura: f32) -> usize {
    let lado = |cols: usize| {
        let linhas = n.div_ceil(cols) as f32;
        (largura / cols as f32 / 16.).min(altura / linhas / 9.)
    };
    (1..=n.clamp(1, 6)).max_by(|a, b| lado(*a).total_cmp(&lado(*b)).then(b.cmp(a))).unwrap_or(1)
}

pub fn lugares(ch: &Chamada, eu: &str, previa: bool) -> Vec<Lugar> {
    let mut l = vec![];
    let de = |p: &Pessoa, canal| Lugar {
        id: p.id.clone(),
        canal,
        nome: p.name.clone(),
        foto: p.foto.clone(),
        mic: p.mic,
        fala: matches!(canal, "mic" | "camera") && ch.falando.contains(&p.id),
        eu: false,
    };
    // Quem mostra a tela se vê no começo, sem rolar: a própria tela ou, escondida, o quadro que a traz de volta.
    let eu = |id: String, canal, mic| Lugar { id, canal, nome: eu.into(), foto: None, mic, fala: false, eu: true };
    let meu = eu(ch.eu.clone(), "mic", ch.mic);
    let (antes, depois) = match (ch.tela, previa) {
        (true, true) => (Some(eu(EU.into(), "screen", false)), Some(meu)),
        (true, false) => (Some(meu), None),
        _ => (None, Some(meu)),
    };
    let aberta = |id: &String, canal| !ch.fechadas.contains(&(id.clone(), canal));
    l.extend(antes);
    l.extend(ch.pessoas.iter().filter(|p| p.screen).map(|p| de(p, "screen")));
    l.extend(ch.extras.iter().filter_map(|(id, canal)| Some(de(ch.pessoas.iter().find(|p| p.id == *id)?, canal))));
    l.retain(|l| l.eu || aberta(&l.id, l.canal));
    l.extend(ch.pessoas.iter().map(|p| de(p, if p.camera && aberta(&p.id, "camera") { "camera" } else { "mic" })));
    l.extend(depois);
    l
}

/// O quadro em destaque: o que a pessoa escolheu ou a primeira tela de alguém.
pub fn grande(ch: &Chamada, todos: &[Lugar]) -> Option<usize> {
    let escolhido = ch.foco.as_ref().and_then(|(id, canal)| todos.iter().position(|l| l.id == *id && l.canal == *canal));
    let tela = || todos.iter().position(|l| l.imagem() && !l.rosto() && (!l.eu || ch.pessoas.is_empty())).filter(|_| !ch.grade);
    escolhido.or_else(tela)
}

impl Janela {
    fn ha_imagem(&self) -> bool {
        self.ch.as_ref().is_some_and(|ch| lugares(ch, "", self.g.previa).iter().any(Lugar::imagem))
    }

    /// Os quadros e, à parte, quem ficou de fora deles.
    fn separar(&self) -> (Vec<Lugar>, Vec<Lugar>) {
        let nome = self.nome();
        let Some(ch) = &self.ch else { return (vec![], vec![]) };
        let mut todos = lugares(ch, &nome, self.g.previa);
        let so = self.g.so_transmissoes && todos.iter().any(Lugar::imagem);
        let ouvintes = if so { todos.extract_if(.., |l| !l.imagem()).collect() } else { vec![] };
        (todos, ouvintes)
    }

    fn palco(&mut self, window: &mut Window, cx: &mut Cx) -> AnyElement {
        let (todos, _) = self.separar();
        let Some(ch) = &self.ch else { return div().into_any_element() };
        if ch.eu.is_empty() {
            return self.entrando(cx).into_any_element();
        }
        match grande(ch, &todos) {
            Some(g) => self.com_foco(todos, g, window, cx),
            None => self.em_grade(todos, window, cx),
        }
    }

    pub fn trocar_grade(&mut self, cx: &mut Cx) {
        if let Some(ch) = &mut self.ch {
            ch.grade = !ch.grade;
            ch.foco = None;
        }
        cx.notify();
    }

    fn chamada(&mut self, window: &mut Window, cx: &mut Cx) -> AnyElement {
        let c = self.cores;
        if self.ch.is_none() {
            return div().into_any_element();
        }
        let (_, ouvintes) = self.separar();
        let palco = self.parte("palco", None, window, cx).filter(|_| !self.cheia).unwrap_or_else(|| self.palco(window, cx));
        if self.cheia {
            return div().size_full().bg(c.video).child(palco).into_any_element();
        }
        let aberta = self.ch.as_ref().is_some_and(|c| c.conversa_aberta);
        let topo = self.parte("topo", None, window, cx).unwrap_or_else(|| self.topo(cx).into_any_element());
        let conversa = aberta
            .then(|| self.parte("conversa", None, window, cx).unwrap_or_else(|| self.conversa(cx).into_any_element()));
        let ha_imagem = self.ha_imagem();
        let controles = self
            .parte("controles", None, window, cx)
            .unwrap_or_else(|| self.controles(&c, ha_imagem, cx).into_any_element());
        coluna()
            .size_full()
            .p(px(18.))
            .gap(px(12.))
            .child(topo)
            .child(
                linha()
                    .flex_1()
                    .min_h_0()
                    .gap(px(12.))
                    .items_start()
                    .child(div().flex_1().min_w_0().h_full().child(palco))
                    .children(conversa),
            )
            .when(!ouvintes.is_empty(), |d| d.child(self.faixa(ouvintes, cx)))
            .children(self.fechadas(cx))
            .child(controles)
            .into_any_element()
    }

    /// O caminho de volta para o que foi fechado.
    fn fechadas(&self, cx: &mut Cx) -> Option<impl IntoElement + use<>> {
        let c = self.cores;
        let ch = self.ch.as_ref()?;
        let l: Vec<_> = ch
            .fechadas
            .iter()
            .filter_map(|(id, canal)| {
                let p = ch.pessoas.iter().find(|p| p.id == *id)?;
                let nome = format!("{} de {}", nome_do_canal(canal)?, p.name);
                Some((id.clone(), *canal, SharedString::from(nome)))
            })
            .collect();
        (!l.is_empty()).then(|| {
            linha()
                .id("fechadas")
                .flex_none()
                .gap(px(8.))
                .overflow_x_scroll()
                .child(div().flex_none().text_size(letra(13.)).text_color(c.fraca).child("Você fechou"))
                .children(l.into_iter().map(|(id, canal, nome)| {
                    botao_vazio(SharedString::from(format!("volta-{id}-{canal}")), false, &c)
                        .h(px(32.))
                        .flex_none()
                        .child(icone("tela", c.destaque_texto).size(px(15.)))
                        .child(div().max_w(px(180.)).truncate().child(nome))
                        .child(div().text_color(c.destaque_texto).child("Ver"))
                        .on_click(cx.listener(move |j, _, _, cx| j.trocar_transmissao(&id, canal, cx)))
                }))
        })
    }

    /// Quem não está mostrando nada, em uma linha, quando a grade é só das transmissões.
    fn faixa(&self, quem: Vec<Lugar>, cx: &mut Cx) -> impl IntoElement {
        let c = self.cores;
        linha().id("faixa").h(px(40.)).flex_none().gap(px(8.)).overflow_x_scroll().children(quem.into_iter().map(|l| {
            let passa = c.destaque_leve;
            let mudo = !l.eu && self.som_de(&l.id, "mic").vale() == 0.;
            let foto = if l.eu { self.minha_foto() } else { self.foto(l.foto.as_deref()) };
            let id = l.id.clone();
            linha()
                .id(SharedString::from(format!("f-{}", l.id)))
                .h(px(38.))
                .pl(px(5.))
                .pr(px(12.))
                .gap(px(8.))
                .flex_none()
                .rounded(canto(12.))
                .bg(c.ficha)
                .border_2()
                .border_color(if l.fala { c.fala } else { gpui::transparent_black() })
                .child(rosto(foto, &l.nome, 28., &c))
                .child(div().max_w(px(130.)).truncate().child(l.rotulo()))
                .when(!l.mic, |d| d.child(icone("mic-mudo", c.fraca).size(px(14.))))
                .when(mudo, |d| d.child(icone("surdo", c.perigo).size(px(14.))))
                .when(!l.eu, |d| {
                    d.cursor_pointer().hover(move |s| s.bg(passa)).on_click(cx.listener(move |j, _, _, cx| {
                        j.dialogo = Some(Dialogo::Volume(id.clone()));
                        cx.notify();
                    }))
                })
        }))
    }

    fn topo(&self, cx: &mut Cx) -> impl IntoElement {
        let c = self.cores;
        let ch = self.ch.as_ref().expect("em chamada");
        let fav = self.g.favoritas.contains(&ch.sala);
        let (s1, s2) = (ch.sala.clone(), ch.sala.clone());
        let voltando = ch.conexao == Some(Conexao::Voltando);
        linha()
            .h(px(34.))
            .gap(px(8.))
            .flex_none()
            .child(titulo(links::nome_da_sala(&ch.sala).to_owned()).truncate())
            .child(
                botao_icone(
                    "ch-fav",
                    if fav { "estrela-cheia" } else { "estrela" },
                    if fav { c.destaque_texto } else { c.fraca },
                    &c,
                )
                .on_click(cx.listener(move |j, _, _, cx| j.favoritar(&s1, cx))),
            )
            .child(
                linha()
                    .gap(px(6.))
                    .text_color(c.fraca)
                    .child(icone("gente", c.fraca))
                    .child(contar(ch.pessoas.len() + 1, "pessoa", "pessoas")),
            )
            .child(div().flex_1())
            .when(!ch.eu.is_empty(), |d| {
                d.child(
                    linha()
                        .gap(px(8.))
                        .text_color(if voltando { c.perigo } else { c.fraca })
                        .child(div().size(px(8.)).rounded_full().bg(if voltando { c.perigo } else { c.ok }))
                        .child(if voltando { "Voltando à sala" } else { "Conectado" }),
                )
            })
            .child(
                botao_icone("ch-cheia", "cheia", c.suave, &c)
                    .on_click(cx.listener(|j, _, w, cx| j.tela_cheia(w, cx))),
            )
            .child(
                botao_vazio("convidar", false, &c)
                    .h(px(34.))
                    .child(icone("copiar", c.destaque_texto))
                    .child("Convidar")
                    .on_click(cx.listener(move |j, _, _, cx| j.copiar_link(&s2, cx))),
            )
    }

    fn entrando(&self, cx: &mut Cx) -> impl IntoElement {
        let c = self.cores;
        let demora = self.ch.as_ref().is_some_and(|c| c.conexao == Some(Conexao::Voltando));
        coluna()
            .size_full()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .rounded(canto(14.))
            .bg(c.ficha)
            .child(img("onca.png").size(px(120.)))
            .child(titulo("Entrando na sala"))
            .child(div().max_w(px(400.)).text_center().text_color(c.fraca).child(if demora {
                "O Go Live está demorando para responder. Continuo tentando."
            } else {
                "Estou fazendo a verificação do Go Live. Se uma janela aparecer, é só concluir nela."
            }))
            .child(botao("desistir", "Cancelar", false, &c).on_click(cx.listener(|j, _, _, cx| j.sair(cx))))
    }

    fn com_foco(&mut self, todos: Vec<Lugar>, g: usize, window: &mut Window, cx: &mut Cx) -> AnyElement {
        let grande = todos[g].clone();
        if self.cheia {
            return self.quadro_ou_do_tema(grande, true, window, cx);
        }
        let outros: Vec<_> = todos.into_iter().enumerate().filter(|(i, _)| *i != g).map(|(_, l)| l).collect();
        linha()
            .size_full()
            .gap(px(10.))
            .items_start()
            .child(div().flex_1().min_w_0().h_full().child(self.quadro_ou_do_tema(grande, true, window, cx)))
            .child(
                coluna()
                    .id("fila")
                    .w(px(200.))
                    .flex_none()
                    .h_full()
                    .gap(px(10.))
                    .overflow_y_scroll()
                    .children(outros.into_iter().map(|l| {
                        div().h(px(127.)).w_full().flex_none().child(self.quadro_ou_do_tema(l, false, window, cx))
                    })),
            )
            .into_any_element()
    }

    fn em_grade(&mut self, todos: Vec<Lugar>, window: &mut Window, cx: &mut Cx) -> AnyElement {
        let n = todos.len();
        if n == 1 && !todos[0].imagem() {
            return self.sozinho(cx).into_any_element();
        }
        // O que sobra da janela depois da lateral, da conversa, do topo e dos controles.
        let janela = window.viewport_size();
        let conversa = self.ch.as_ref().is_some_and(|c| c.conversa_aberta);
        let largura = f32::from(janela.width) - if self.cheia { 0. } else { self.largura_da_lateral() + 80. + if conversa { 276. } else { 0. } };
        let altura = f32::from(janela.height) - if self.cheia { 0. } else { 280. };
        let colunas = colunas_para(n, largura.max(1.), altura.max(1.));
        let linhas: Vec<Vec<Lugar>> = todos.chunks(colunas).map(<[_]>::to_vec).collect();
        coluna()
            .id("grade")
            .size_full()
            .gap(px(10.))
            .overflow_y_scroll()
            .children(linhas.into_iter().map(|l| {
                let sobra = (colunas - l.len()) as f32 / colunas as f32 / 2.;
                linha().flex_1().min_h(px(140.)).w_full().px(relative(sobra)).gap(px(10.)).children(
                    l.into_iter().map(|x| div().flex_1().min_w_0().h_full().child(self.quadro_ou_do_tema(x, false, window, cx))),
                )
            }))
            .into_any_element()
    }

    fn sozinho(&self, cx: &mut Cx) -> impl IntoElement + use<> {
        let c = self.cores;
        let ch = self.ch.as_ref().expect("em chamada");
        let sala = ch.sala.clone();
        coluna()
            .size_full()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .rounded(canto(14.))
            .bg(c.mata.opacity(0.16))
            .child(rosto(self.minha_foto(), &self.nome(), 120., &c))
            .child(titulo("Só você por aqui").mt(px(8.)))
            .when(ch.tela, |d| {
                d.child(
                    botao("ver-previa", "Ver minha tela", false, &c)
                        .on_click(cx.listener(|j, _, _, cx| j.ver_previa(true, cx))),
                )
            })
            .child(div().max_w(px(380.)).text_center().text_color(c.suave).child(if ch.tela {
                "Sua tela está pronta: quem entrar já vê. Mande o link da sala."
            } else {
                "Mande o link da sala para quem você quer chamar."
            }))
            .child(
                botao("chamar", "Copiar link", false, &c)
                    .mt(px(6.))
                    .on_click(cx.listener(move |j, _, _, cx| j.copiar_link(&sala, cx))),
            )
    }

    /// A imagem de alguém, sem nada em cima.
    pub fn so_a_imagem(&mut self, l: &Lugar, window: &mut Window, cx: &mut Cx) -> Vec<AnyElement> {
        if !l.imagem() {
            return vec![];
        }
        self.mostrando.insert((l.id.clone(), l.canal));
        self.imagem_de_alguem(l, window, cx)
    }

    fn imagem_de_alguem(&self, l: &Lugar, window: &mut Window, cx: &mut Cx) -> Vec<AnyElement> {
        let c = self.cores;
        let video = self.videos.get(&(l.id.clone(), l.canal.to_owned())).cloned();
        let (quem, canal, v, pede) = (l.id.clone(), l.canal, video.clone(), self.canal());
        // Quem envia recebe o tamanho deste quadro: não chega imagem maior do que se vê.
        let mede = canvas(
            move |b, window, cx: &mut App| {
                let e = window.scale_factor();
                let m: (f32, f32) = ((b.size.width * e).into(), (b.size.height * e).into());
                let m = (m.0 as u32, m.1 as u32);
                let muda = match &v {
                    Some(v) => v.update(cx, |v, _| std::mem::replace(&mut v.medida, m) != m),
                    None => true,
                };
                if muda {
                    let _ = pede.send(Pedido::Cabe { id: quem.clone(), canal, largura: m.0, altura: m.1 });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let imagem = match video {
            Some(v) => img_do_video(&v, window, cx),
            None => div().text_color(c.texto_video.opacity(0.75)).child("A imagem está chegando").into_any_element(),
        };
        vec![imagem, mede.into_any_element()]
    }

    pub fn quadro(&self, l: Lugar, grande: bool, window: &mut Window, cx: &mut Cx) -> impl IntoElement {
        let c = self.cores;
        let ch = self.ch.as_ref().expect("em chamada");
        let tom = [c.destaque, c.mata, c.noite][fundo(&l.nome)];
        let atras = if l.imagem() { c.video } else { tom.opacity(0.22) };
        let rotulo = l.rotulo();
        let foto = if l.eu { self.minha_foto() } else { self.foto(l.foto.as_deref()) };
        let som = l.som().filter(|_| !l.eu).map(|canal| (canal, self.som_de(&l.id, canal)));
        let (id3, id4) = (l.id.clone(), l.id.clone());
        let (id, canal, id2) = (l.id.clone(), l.canal, l.id.clone());
        let chave = SharedString::from(format!("q-{}-{}", l.id, l.canal));
        let (id5, grupo) = (l.id.clone(), chave.clone());
        div()
            .id(chave.clone())
            .group(chave.clone())
            .size_full()
            .relative()
            .overflow_hidden()
            .rounded(canto(if self.cheia { 0. } else { 14. }))
            .bg(atras)
            .flex()
            .items_center()
            .justify_center()
            .when(l.imagem(), |d| {
                d.cursor_pointer()
                    .children(self.imagem_de_alguem(&l, window, cx))
                    .on_click(cx.listener(move |j, e: &ClickEvent, w, cx| {
                        if e.click_count() == 2 {
                            if !j.cheia {
                                j.focar(id.clone(), canal, cx);
                            }
                            j.tela_cheia(w, cx);
                        } else if !j.cheia {
                            j.focar(id.clone(), canal, cx);
                        }
                    }))
            })
            .when(!l.imagem(), |d| {
                d.child(rosto(foto, &l.nome, if grande { 160. } else { 84. }, &c)).when(ch.tela && l.eu && !self.g.previa, |d| {
                    d.child(
                        div()
                            .id("previa-volta")
                            .cursor_pointer()
                            .on_click(cx.listener(|j, _, _, cx| j.ver_previa(true, cx)))
                            .absolute()
                            .top(px(8.))
                            .px(px(10.))
                            .py(px(4.))
                            .rounded(canto(8.))
                            .bg(c.destaque)
                            .text_color(c.no_destaque)
                            .text_size(letra(12.))
                            .child("Mostrando sua tela · Ver"),
                    )
                })
            })
            .child(
                linha()
                    .id(SharedString::from(format!("{chave}-nome")))
                    .absolute()
                    .left(px(8.))
                    .bottom(px(8.))
                    .max_w(relative(0.72))
                    .h(px(26.))
                    .px(px(10.))
                    .gap(px(6.))
                    .rounded(canto(8.))
                    .bg(c.sobre_video)
                    .text_color(c.texto_video)
                    .text_size(letra(13.))
                    .when(l.rosto(), |d| {
                        d.child(
                            icone(if l.mic { "mic" } else { "mic-mudo" }, if l.mic { c.texto_video } else { MUDO_NO_VIDEO })
                                .size(px(14.)),
                        )
                    })
                    .child(div().truncate().child(rotulo))
                    .when(l.eu && l.canal == "screen", |d| {
                        d.child(div().id("previa-esconde").opacity(0.8).cursor_pointer().child("· Esconder").on_click(
                            cx.listener(|j, _, _, cx| {
                                cx.stop_propagation();
                                j.ver_previa(false, cx)
                            }),
                        ))
                    })
                    .children(som.filter(|(_, s)| !s.mudo && (s.volume - 1.).abs() > 0.01).map(|(_, s)| {
                        div().opacity(0.8).child(format!("{:.0}%", s.volume * 100.))
                    }))
                    .when(!l.eu, |d| {
                        d.cursor_pointer().on_click(cx.listener(move |j, _, _, cx| {
                            cx.stop_propagation();
                            j.dialogo = Some(Dialogo::Volume(id2.clone()));
                            cx.notify();
                        }))
                    }),
            )
            .when(l.imagem() && !l.eu && !self.cheia, |d| {
                d.child(
                    linha()
                        .id(SharedString::from(format!("{chave}-fecha")))
                        .absolute()
                        .right(px(8.))
                        .top(px(8.))
                        .h(px(26.))
                        .px(px(7.))
                        .gap(px(6.))
                        .rounded(canto(8.))
                        .bg(c.sobre_video)
                        .text_color(c.texto_video)
                        .text_size(letra(13.))
                        .cursor_pointer()
                        .invisible()
                        .group_hover(grupo, |s| s.visible())
                        .hover(move |s| s.bg(c.alerta_video))
                        .child(icone("fechar", c.texto_video).size(px(14.)))
                        .when(grande, |d| d.child("Fechar"))
                        .on_click(cx.listener(move |j, _, _, cx| {
                            cx.stop_propagation();
                            j.trocar_transmissao(&id5, canal, cx)
                        })),
                )
            })
            // O som deste quadro: um toque cala só ele, o outro botão do mouse abre o volume.
            .children(som.map(|(canal, s)| {
                let mudo = s.vale() == 0.;
                linha()
                    .id(SharedString::from(format!("{chave}-som")))
                    .absolute()
                    .right(px(8.))
                    .bottom(px(8.))
                    .h(px(26.))
                    .px(px(7.))
                    .gap(px(6.))
                    .rounded(canto(8.))
                    .bg(if mudo { c.alerta_video } else { c.sobre_video })
                    .text_color(c.texto_video)
                    .text_size(letra(13.))
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.85))
                    .child(icone(if mudo { "surdo" } else { "som" }, c.texto_video).size(px(15.)))
                    .when(mudo && grande, |d| d.child("Mudo para você"))
                    .on_click(cx.listener(move |j, _, _, cx| {
                        cx.stop_propagation();
                        j.trocar_mudo(&id3, canal, cx)
                    }))
            }))
            .when(!l.eu, |d| {
                d.on_mouse_down(MouseButton::Right, cx.listener(move |j, _, _, cx| {
                    j.dialogo = Some(Dialogo::Volume(id4.clone()));
                    cx.notify();
                }))
            })
            .when(l.fala, |d| {
                d.child(div().absolute().inset_0().rounded(canto(14.)).border_2().border_color(c.fala))
            })
    }

    fn controles(&self, c: &Cores, ha_imagem: bool, cx: &mut Cx) -> impl IntoElement {
        let ch = self.ch.as_ref().expect("em chamada");
        let (ficha, cheio) = (c.ficha, c.destaque.opacity(0.88));
        let b = |id: &'static str, icon: &'static str, nome: &'static str, cor: Hsla| {
            coluna()
                .id(id)
                .w(px(86.))
                .flex_shrink(1.)
                .min_w_0()
                .h(px(56.))
                .items_center()
                .justify_center()
                .gap(px(4.))
                .rounded(canto(12.))
                .cursor_pointer()
                .text_size(letra(12.))
                .text_color(cor)
                .hover(move |s| s.bg(if id == "b-tela" { cheio } else { ficha }))
                .active(|s| s.opacity(0.7))
                .child(icone(icon, cor))
                .child(nome)
        };
        let nao_lidas = ch.nao_lidas;
        linha()
            .h(px(56.))
            .gap(px(8.))
            .flex_none()
            .justify_center()
            .child(
                b(
                    "b-mic",
                    if ch.mic { "mic" } else { "mic-mudo" },
                    if ch.mic { "Microfone" } else { "Mudo" },
                    if ch.mic { c.suave } else { c.perigo },
                )
                .on_click(cx.listener(|j, _, _, cx| j.trocar_mic(cx))),
            )
            .child(
                b(
                    "b-som",
                    if ch.surdo { "surdo" } else { "som" },
                    if ch.surdo { "Sem vozes" } else { "Vozes" },
                    if ch.surdo { c.perigo } else { c.suave },
                )
                .on_click(cx.listener(|j, _, _, cx| j.trocar_surdo(cx))),
            )
            .child(
                b(
                    "b-tela",
                    if ch.tela { "parar-tela" } else { "tela" },
                    if ch.tela {
                        "Parar tela"
                    } else if ch.escolhendo {
                        "Escolhendo"
                    } else {
                        "Mostrar tela"
                    },
                    c.no_destaque,
                )
                .bg(c.destaque)
                .on_click(cx.listener(|j, _, _, cx| j.botao_tela(cx))),
            )
            .when(ch.tela, |d| {
                d.child(
                    b("b-trocar", "trocar", if ch.escolhendo { "Escolhendo" } else { "Trocar tela" }, c.suave)
                        .on_click(cx.listener(|j, _, _, cx| j.trocar_tela(cx))),
                )
                .child(
                    b("b-ajustar", "ajustes", "Ajustar", c.suave)
                        .on_click(cx.listener(|j, _, _, cx| j.abrir_mostrar(cx))),
                )
            })
            .child(b("b-org", "grade", if ch.grade { "Destacar" } else { "Grade" }, c.suave).on_click(cx.listener(
                |j, _, _, cx| j.trocar_grade(cx),
            )))
            .when(ha_imagem || self.g.so_transmissoes, |d| {
                let so = self.g.so_transmissoes;
                d.child(
                    b("b-so", "so-telas", if so { "Ver todos" } else { "Só telas" }, if so { c.destaque_texto } else { c.suave })
                        .on_click(cx.listener(|j, _, _, cx| j.trocar_so_transmissoes(cx))),
                )
            })
            .child(
                b("b-conv", "conversa", "Conversa", if ch.conversa_aberta { c.destaque_texto } else { c.suave })
                    .relative()
                    .when(nao_lidas > 0, |d| {
                        d.child(
                            linha()
                                .absolute()
                                .top(px(4.))
                                .right(px(18.))
                                .min_w(px(18.))
                                .h(px(18.))
                                .px(px(5.))
                                .justify_center()
                                .rounded_full()
                                .bg(c.destaque)
                                .text_color(c.no_destaque)
                                .text_size(letra(11.))
                                .child(if nao_lidas > 99 { "99+".into() } else { nao_lidas.to_string() }),
                        )
                    })
                    .on_click(cx.listener(|j, _, w, cx| j.trocar_conversa(w, cx))),
            )
            .child(div().w(px(12.)))
            .child(
                b("b-sair", "sair", "Sair", c.perigo)
                    .bg(c.perigo.opacity(0.14))
                    .on_click(cx.listener(|j, _, _, cx| j.sair(cx))),
            )
    }

    fn conversa(&self, cx: &mut Cx) -> impl IntoElement {
        let c = self.cores;
        let ch = self.ch.as_ref().expect("em chamada");
        let mut antes = "";
        let mut linhas = vec![];
        for m in &ch.conversa {
            let junto = antes == m.de;
            antes = &m.de;
            let anexos = (m.anexos > 0).then(|| contar(m.anexos, "anexo (abra no site)", "anexos (abra no site)"));
            linhas.push(
                coluna()
                    .flex_none()
                    .pt(px(if junto { 2. } else { 12. }))
                    .when(!junto, |d| {
                        d.child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(letra(13.))
                                .text_color(if m.de == ch.eu { c.destaque_texto } else { c.suave })
                                .child(if m.de == ch.eu { "Você".to_owned() } else { m.nome.clone() }),
                        )
                    })
                    .when(!m.texto.is_empty(), |d| d.child(div().w_full().child(m.texto.clone())))
                    .children(anexos.map(|a| div().text_color(c.fraca).text_size(letra(13.)).child(a))),
            );
        }
        coluna()
            .w(px(264.))
            .flex_none()
            .h_full()
            .rounded(canto(14.))
            .bg(c.cartao)
            .border_1()
            .border_color(c.borda)
            .overflow_hidden()
            .child(
                coluna()
                    .id("mensagens")
                    .flex_1()
                    .min_h_0()
                    .px(px(14.))
                    .pb(px(10.))
                    .overflow_y_scroll()
                    .track_scroll(&ch.rolagem)
                    .when(ch.conversa.is_empty(), |d| {
                        d.child(
                            div()
                                .pt(px(20.))
                                .text_color(c.fraca)
                                .child("Ninguém escreveu ainda. O que você mandar aqui, a sala toda vê."),
                        )
                    })
                    .children(linhas),
            )
            .child(
                linha()
                    .p(px(8.))
                    .gap(px(6.))
                    .border_t_1()
                    .border_color(c.linha)
                    .child(caixa(&self.campos.mensagem, &c).flex_1().min_w_0())
                    .child(
                        botao_icone("enviar", "enviar", c.destaque_texto, &c)
                            .on_click(cx.listener(|j, _, _, cx| j.dizer(cx))),
                    ),
            )
    }

    // --- por cima de tudo ---

    fn cartao_do_parceiro(&self, cx: &mut Cx) -> Option<impl IntoElement + use<>> {
        let c = self.cores;
        let (p, imagem, saindo) = self.parceiro.as_ref()?;
        let saindo = *saindo;
        let (id, link) = (p.id.clone(), p.link.clone());
        let cartao = coluna()
            .absolute()
            .right(px(28.))
            .bottom(px(84.))
            .w(px(300.))
            .rounded(canto(18.))
            .bg(c.cartao)
            .border_1()
            .border_color(c.borda)
            .shadow(sombra(&c))
            .overflow_hidden()
            .occlude()
            .children(imagem.clone().map(|i| img(i).w_full().h(px(140.)).object_fit(ObjectFit::Cover)))
            .child(
                coluna()
                    .p(px(14.))
                    .gap(px(6.))
                    .child(
                        linha()
                            .child(secao("Parceiro do Go Live", &c).flex_1())
                            .child(
                                botao_icone("fecha-parceiro", "fechar", c.fraca, &c)
                                    .size(px(24.))
                                    .on_click(cx.listener(|j, _, _, cx| j.fechar_parceiro(cx))),
                            ),
                    )
                    .child(div().text_size(letra(16.)).font_weight(FontWeight::SEMIBOLD).child(p.titulo.clone()))
                    .child(div().line_clamp(3).text_color(c.fraca).child(p.descricao.clone()))
                    .when(!p.link.is_empty(), |d| {
                        let rotulo = if p.botao.is_empty() { "Conhecer".into() } else { p.botao.clone() };
                        d.child(botao("parceiro", rotulo, true, &c).mt(px(6.)).on_click(cx.listener(
                            move |j, _, _, cx| {
                                j.pedir(Pedido::ParceiroClicado { id: id.clone(), onde: "card" });
                                crate::pacote::abrir(&link, cx);
                                j.fechar_parceiro(cx);
                            },
                        )))
                    }),
            );
        Some(cartao.with_animation(
            SharedString::from(format!("parceiro-{}-{saindo}", p.id)),
            Animation::new(dura(if saindo { 240 } else { 420 })).with_easing(suave),
            move |d, t| {
                let fora = if saindo { t } else { 1. - t };
                d.right(px(28. - fora * 340.))
            },
        ))
    }

    fn pausa(&self, window: &mut Window, cx: &mut Cx) -> Option<impl IntoElement + use<>> {
        let c = self.cores;
        let p: &Pausa = self.ch.as_ref()?.pausa.as_ref()?;
        let video = self.videos.get(&(PAUSA.to_owned(), PAUSA.to_owned())).cloned();
        let parceiro = p.parceiro.clone();
        let (pode, voltando) = (p.pode, p.voltando);
        let rotulo = if voltando {
            "Voltando".into()
        } else if pode {
            "Continuar mostrando".into()
        } else {
            format!("Continuar em {} s", p.faltam)
        };
        let cartao = coluna()
            .w(px(600.))
            .gap(px(12.))
            .child(titulo("Pausa rapidinha"))
            .child(div().text_color(c.fraca).child(
                "Sua tela está pausada para quem assiste. O som da chamada continua. É assim que o Go Live se paga.",
            ))
            .when(parceiro.is_some(), |d| {
                d.child(
                    div()
                        .h(px(315.))
                        .w_full()
                        .rounded(canto(14.))
                        .overflow_hidden()
                        .bg(c.video)
                        .flex()
                        .items_center()
                        .justify_center()
                        .children(video.map(|v| img_do_video(&v, window, cx))),
                )
            })
            .child(
                linha()
                    .gap(px(8.))
                    .child(botao("sem-anuncio", "Sem anúncios com o Pro", false, &c).on_click(cx.listener(
                        |_, _, _, cx| crate::pacote::abrir(&format!("{SITE}/pro"), cx),
                    )))
                    .children(parceiro.filter(|p| !p.link.is_empty()).map(|p| {
                        let rotulo = if p.botao.is_empty() { p.titulo } else { p.botao };
                        botao("pausa-link", rotulo, false, &c).on_click(cx.listener(move |j, _, _, cx| {
                            j.pedir(Pedido::ParceiroClicado { id: p.id.clone(), onde: "gate" });
                            crate::pacote::abrir(&p.link, cx);
                        }))
                    }))
                    .child(div().flex_1())
                    .child(
                        botao("pausa-fim", rotulo, true, &c)
                            .when(!pode || voltando, |d| d.opacity(0.55).cursor_default())
                            .on_click(cx.listener(|j, _, _, _| j.pedir(Pedido::PausaVista))),
                    ),
            )
            .child(
                div()
                    .id("parar-na-pausa")
                    .text_color(c.fraca)
                    .text_size(letra(13.))
                    .cursor_pointer()
                    .underline()
                    .child("Parar de mostrar a tela")
                    .on_click(cx.listener(|j, _, _, _| j.pedir(Pedido::PararTela))),
            );
        Some(self.sobre("pausa", cartao))
    }

    fn sobre(&self, id: &'static str, dentro: Div) -> impl IntoElement + use<> {
        let c = self.cores;
        div()
            .absolute()
            .inset_0()
            .pb(px(56.))
            .flex()
            .items_center()
            .justify_center()
            .bg(c.veu)
            .occlude()
            .child(
                div()
                    .p(px(24.))
                    .rounded(canto(22.))
                    // Sempre opaco: por cima de um vídeo, um tema transparente não daria para ler.
                    .bg(degrade(estilo(|e| e.angulo_folha), c.folha.map(|f| Hsla { a: 1., ..f })))
                    .border_1()
                    .border_color(c.borda)
                    .shadow(sombra(&c))
                    .child(dentro)
                    .with_animation(
                        id,
                        Animation::new(dura(220)).with_easing(suave),
                        |d, t| d.opacity(t).mt(px((1. - t) * 14.)),
                    ),
            )
    }

    fn dialogo(&self, window: &Window, cx: &mut Cx) -> Option<impl IntoElement + use<>> {
        let c = self.cores;
        let texto = |t: &str| div().text_color(c.fraca).child(t.to_owned());
        let cancela = |cx: &mut Cx| {
            botao("cancelar", "Cancelar", false, &c).on_click(cx.listener(|j, _, w, cx| j.fechar(w, cx)))
        };
        let pe = || linha().gap(px(8.)).pt(px(6.)).justify_end();
        let base = |t: &str| coluna().w(px(440.)).gap(px(12.)).child(titulo(t.to_owned()));
        let (id, dentro) = match self.dialogo.as_ref()? {
            Dialogo::Nome { .. } => (
                "d-nome",
                base("Como você quer aparecer?")
                    .child(texto("É o nome que a sala vê. Dá para trocar depois em Ajustes."))
                    .child(caixa(&self.campos.nome, &c))
                    .child(pe().child(cancela(cx)).child(
                        botao("ok-nome", "Continuar", true, &c)
                            .on_click(cx.listener(|j, _, _, cx| j.confirmar_nome(cx))),
                    )),
            ),
            Dialogo::JaExiste(sala) => {
                let s = sala.clone();
                (
                    "d-ja-existe",
                    base("Já tem uma sala com esse nome")
                        .child(texto(&format!("“{sala}” é pública e está aberta agora. Entre nela, ou volte e escolha outro nome.")))
                        .child(pe().child(cancela(cx)).child(
                            botao("ok-ja-existe", "Entrar nela", true, &c)
                                .on_click(cx.listener(move |j, _, _, cx| j.entrar_ou_voltar(s.clone(), cx))),
                        )),
                )
            }
            Dialogo::NaoExiste(sala) => {
                let s = sala.clone();
                (
                    "d-nao-existe",
                    base("Essa sala não está aberta")
                        .child(texto(&format!(
                            "Ninguém está em “{}” agora. Confira se o código está certo, ou abra a sala você mesmo.",
                            links::nome_da_sala(sala)
                        )))
                        .child(pe().child(cancela(cx)).child(
                            botao("ok-abrir", "Abrir a sala", true, &c)
                                .on_click(cx.listener(move |j, _, _, cx| j.entrar(s.clone(), false, cx))),
                        )),
                )
            }
            Dialogo::OutroAparelho(sala) => {
                let s = sala.clone();
                (
                    "d-outro",
                    base("Você já está nesta sala em outro aparelho")
                        .child(texto("Entrar aqui não derruba o outro: os dois ficam na sala, numerados na lista."))
                        .child(pe().child(cancela(cx)).child(
                            botao("ok-outro", "Entrar mesmo assim", true, &c)
                                .on_click(cx.listener(move |j, _, _, cx| j.entrar(s.clone(), true, cx))),
                        )),
                )
            }
            Dialogo::Aviso { titulo, texto: t } => (
                "d-aviso",
                base(titulo).child(texto(t)).child(
                    pe().child(
                        botao("ok-aviso", "Entendi", true, &c).on_click(cx.listener(|j, _, w, cx| j.fechar(w, cx))),
                    ),
                ),
            ),
            Dialogo::Conta { esperando, erro } => (
                "d-conta",
                base("Entrar na conta do Go Live")
                    .child(texto(if esperando.is_some() {
                        "Termine na janela que abriu, com a página do Go Live: usuário e senha, Discord ou conta nova. Este app não vê a senha, só guarda a sessão que o site criar. O Google pode recusar o login nessa janela."
                    } else {
                        "O login é feito na página do próprio Go Live, em uma janela à parte."
                    }))
                    .children(erro.clone().map(|e| div().text_color(c.perigo).child(e)))
                    .child(pe().child(cancela(cx)).when(esperando.is_none(), |d| {
                        d.child(
                            botao("ok-conta", "Tentar de novo", true, &c)
                                .on_click(cx.listener(|j, _, _, cx| j.abrir_conta(cx))),
                        )
                    })),
            ),
            Dialogo::ApagarTema { id, nome } => {
                let id = id.clone();
                (
                    "d-apagar-tema",
                    base("Apagar este tema?")
                        .child(texto(&format!(
                            "“{nome}” sai deste computador{} e não dá para trazer de volta.",
                            if temas::pasta_de(&self.pasta, &id).is_some() { ", com a pasta inteira dele," } else { "" }
                        )))
                        .child(pe().child(cancela(cx)).child(
                            botao("ok-apagar-tema", "Apagar", true, &c)
                                .on_click(cx.listener(move |j, _, _, cx| j.apagar_tema(&id, cx))),
                        )),
                )
            }
            Dialogo::Volume(id) => ("d-volume", self.volumes(id, cx)?),
            Dialogo::Perfil(e) => ("d-perfil", self.perfil_aberto(e.as_ref(), window, cx)),
            Dialogo::Queda { relato, sala } => {
                let sala = sala.clone();
                (
                    "d-queda",
                    base("O app fechou sozinho da outra vez")
                        .w(px(560.))
                        .child(texto(
                            "Isto ficou anotado neste computador e não foi enviado a ninguém. Se quiser ajudar a corrigir, copie e mande para quem cuida do app.",
                        ))
                        .child(
                            div()
                                .id("relato")
                                .max_h(px(200.))
                                .p(px(12.))
                                .rounded(canto(12.))
                                .bg(c.ficha)
                                .overflow_y_scroll()
                                .text_size(letra(12.))
                                .text_color(c.suave)
                                .child(relato.clone()),
                        )
                        .child(
                            pe().child(
                                botao("q-copiar", "Copiar relatório", false, &c)
                                    .on_click(cx.listener(|j, _, _, cx| j.copiar_queda(cx))),
                            )
                            .child(div().flex_1())
                            .child(
                                botao("q-fechar", "Fechar", sala.is_none(), &c)
                                    .on_click(cx.listener(|j, _, w, cx| j.fechar(w, cx))),
                            )
                            .children(sala.map(|s| {
                                botao("q-voltar", "Voltar para a sala", true, &c)
                                    .on_click(cx.listener(move |j, _, _, cx| j.entrar(s.clone(), false, cx)))
                            })),
                        ),
                )
            }
            Dialogo::Mostrar => ("d-mostrar", self.mostrar_tela(window, cx)),
        };
        Some(self.sobre(id, dentro))
    }

    /// Voz, tela e arquivos de uma pessoa, cada um com o seu som.
    fn volumes(&self, id: &str, cx: &mut Cx) -> Option<Div> {
        const MAIOR: f64 = 3.;
        let c = self.cores;
        let ch = self.ch.as_ref()?;
        let p = ch.pessoas.iter().find(|p| p.id == id)?;
        let extras = ch.extras.iter().filter(|(de, c)| de == id && !c.starts_with("camera")).map(|(_, c)| *c);
        let canais: Vec<&'static str> = ["mic"].into_iter().chain(p.screen.then_some("screen")).chain(extras).collect();
        let linhas = canais.into_iter().map(|canal| {
            let s = self.som_de(id, canal);
            let (i1, i2) = (id.to_owned(), id.to_owned());
            let mudo = s.vale() == 0.;
            let video = if canal == "mic" { "camera" } else { canal };
            let saude = ch.saude.get(&(id.to_owned(), video)).map(|s| {
                let (texto, bem) = como_chega(s);
                coluna()
                    .gap(px(2.))
                    .p(px(10.))
                    .rounded(canto(12.))
                    .bg(c.ficha)
                    .text_size(letra(13.))
                    .child(div().text_color(if bem { c.ok } else { c.destaque_texto }).child(texto))
                    .child(div().text_size(letra(12.)).text_color(c.fraca).child(numeros_da_imagem(s)))
            });
            coluna()
                .gap(px(2.))
                .children(saude.map(|s| s.mb(px(4.))))
                .child(div().font_weight(FontWeight::MEDIUM).child(nome_do_canal(canal).unwrap_or_else(|| "Voz".into())))
                .child(
                    linha()
                        .gap(px(12.))
                        .child(
                            botao_icone(
                                SharedString::from(format!("v-mudo-{canal}")),
                                if mudo { "surdo" } else { "som" },
                                if mudo { c.perigo } else { c.tinta },
                                &c,
                            )
                            .bg(c.ficha)
                            .on_click(cx.listener(move |j, _, _, cx| j.trocar_mudo(&i1, canal, cx))),
                        )
                        .child(regua(
                            format!("v-{canal}").into(),
                            if mudo { 0. } else { (s.volume / MAIOR) as f32 },
                            &c,
                            cx,
                            move |j, v, cx| {
                                // De 5 em 5: perto do normal, para nele.
                                let volume = (f64::from(v) * MAIOR * 20.).round() / 20.;
                                let volume = if (volume - 1.).abs() < 0.06 { 1. } else { volume };
                                j.mudar_som(&i2, canal, guardado::Som { volume, mudo: false }, cx)
                            },
                        ))
                        .child(div().w(px(52.)).text_right().child(if mudo {
                            "Mudo".to_owned()
                        } else {
                            format!("{:.0}%", s.volume * 100.)
                        })),
                )
        });
        Some(
            coluna()
                .w(px(440.))
                .gap(px(14.))
                .child(
                    linha()
                        .gap(px(12.))
                        .child(rosto(self.foto(p.foto.as_deref()), &p.name, 42., &c))
                        .child(titulo(p.name.clone()).min_w_0().truncate()),
                )
                .child(div().text_color(c.fraca).child(if p.conta.is_some() {
                    "Muda só para você, e fica assim nas próximas chamadas."
                } else {
                    "Muda só para você."
                }))
                .children(linhas.collect::<Vec<_>>())
                .child(linha().justify_end().child(botao("v-ok", "Pronto", true, &c).on_click(cx.listener(|j, _, w, cx| {
                    j.gravar();
                    j.fechar(w, cx)
                })))),
        )
    }

    fn perfil_aberto(&self, e: Option<&Editando>, window: &Window, cx: &mut Cx) -> Div {
        let c = self.cores;
        let base = coluna().w(px(560.)).gap(px(14.)).child(titulo("Seu perfil"));
        let cancela = botao("cancelar", "Cancelar", false, &c).on_click(cx.listener(|j, _, w, cx| j.fechar(w, cx)));
        let Some(e) = e else {
            return base
                .child(div().text_color(c.fraca).child("Buscando seu perfil no Go Live."))
                .child(linha().justify_end().child(cancela));
        };
        let atual = match &e.foto {
            Some(Some(f)) => e.minha.clone().or_else(|| self.foto(Some(f))),
            Some(None) => None,
            None => self.foto(e.antes.foto.as_deref()),
        };
        let campo = |nome: &'static str, campo| {
            coluna()
                .flex_1()
                .min_w_0()
                .gap(px(6.))
                .child(div().text_size(letra(13.)).text_color(c.suave).child(nome))
                .child(caixa(campo, &c))
        };
        let escolhida = e.foto.as_ref().unwrap_or(&e.antes.foto).clone();
        let fotos: Vec<_> = e
            .fotos
            .livres
            .iter()
            .chain(&e.fotos.galeria)
            .enumerate()
            .map(|(i, url)| {
                let aqui = escolhida.as_ref() == Some(url);
                let vai = url.clone();
                div()
                    .id(("foto", i))
                    .p(px(3.))
                    .rounded(canto(20.))
                    .border_2()
                    .border_color(if aqui { c.destaque } else { gpui::transparent_black() })
                    .cursor_pointer()
                    .child(rosto(self.foto(Some(url)), url, 48., &c))
                    .on_click(cx.listener(move |j, _, _, cx| j.escolher_foto(Some(vai.clone()), cx)))
            })
            .collect();
        let altura = (f32::from(window.viewport_size().height) - 560.).clamp(70., 190.);
        base.child(
            linha()
                .gap(px(16.))
                .child(rosto(atual, &e.antes.nome, 84., &c))
                .child(
                    coluna()
                        .flex_1()
                        .gap(px(8.))
                        .child(
                            linha()
                                .gap(px(8.))
                                .when(e.fotos.envia, |d| {
                                    d.child(
                                        botao_vazio("foto-minha", false, &c)
                                            .child(icone("imagem", c.destaque_texto))
                                            .child("Escolher do computador")
                                            .on_click(cx.listener(|j, _, _, cx| j.foto_do_computador(cx))),
                                    )
                                })
                                .when(escolhida.is_some(), |d| {
                                    d.child(
                                        botao("sem-foto", "Tirar foto", false, &c)
                                            .on_click(cx.listener(|j, _, _, cx| j.escolher_foto(None, cx))),
                                    )
                                }),
                        )
                        .when(!e.fotos.envia, |d| {
                            d.child(
                                div()
                                    .text_size(letra(13.))
                                    .text_color(c.fraca)
                                    .child("Escolha uma das fotos abaixo. Usar uma sua faz parte do Go Live Pro."),
                            )
                        }),
                ),
        )
        .when(!fotos.is_empty(), |d| {
            d.child(
                div()
                    .id("fotos")
                    .flex()
                    .flex_wrap()
                    .gap(px(4.))
                    .max_h(px(altura))
                    .overflow_y_scroll()
                    .children(fotos),
            )
        })
        .child(
            linha()
                .gap(px(12.))
                .child(campo("Nome que aparece", &self.campos.apelido))
                .child(campo("Usuário", &self.campos.usuario)),
        )
        .child(campo("Sobre você", &self.campos.bio))
        .child(
            div()
                .text_size(letra(13.))
                .text_color(c.fraca)
                .child("O usuário é o do seu login e só muda duas vezes por semana."),
        )
        .children(e.erro.clone().map(|e| div().text_color(c.perigo).child(e)))
        .child(
            linha()
                .gap(px(8.))
                .justify_end()
                .child(cancela)
                .child(
                    botao("ok-perfil", if e.salvando { "Salvando" } else { "Salvar" }, true, &c)
                        .when(e.salvando, |d| d.opacity(0.6))
                        .on_click(cx.listener(|j, _, _, cx| j.salvar_perfil(cx))),
                ),
        )
    }

    fn mostrar_tela(&self, window: &Window, cx: &mut Cx) -> Div {
        let c = self.cores;
        let e = &self.g.envio;
        #[cfg(windows)]
        let telas = self.lista_de_telas(cx);
        let prontas = PRONTAS.iter().enumerate().map(|(i, p)| {
            let aqui = e.e(p);
            let falta = p.plano().filter(|r| !self.tem(r)).is_some();
            coluna()
                .id(("pronta", i))
                .flex_1()
                .min_w_0()
                .p(px(12.))
                .gap(px(4.))
                .rounded(canto(14.))
                .border_2()
                .border_color(if aqui { c.destaque } else { c.borda })
                .bg(if aqui { c.destaque_leve } else { c.cartao })
                .cursor_pointer()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if aqui { c.destaque_texto } else { c.tinta })
                        .child(linha().gap(px(6.)).child(p.nome).when(falta, |d| d.child(pro(&c)))),
                )
                .child(div().text_size(letra(12.)).text_color(c.fraca).child(p.para))
                .on_click(cx.listener(move |j, _, _, cx| {
                    j.som(Som::Toque);
                    if falta { j.e_do_pro(cx) } else { j.envio(|e| e.usar(&PRONTAS[i]), cx) }
                }))
        });
        let resumo = if PRONTAS.iter().any(|p| e.e(p)) {
            "Ajustes técnicos".to_owned()
        } else {
            format!("Ajustes técnicos · personalizado, {}p a {} quadros", e.altura, e.fps)
        };
        let dentro = coluna().gap(px(14.));
        #[cfg(windows)]
        let dentro = dentro.child(telas);
        let dentro = dentro
            .child(linha().items_stretch().gap(px(8.)).children(prontas))
            .child(self.som_da_tela(cx))
            .child(
                linha()
                    .id("tecnico")
                    .gap(px(8.))
                    .cursor_pointer()
                    .text_color(c.destaque_texto)
                    .font_weight(FontWeight::MEDIUM)
                    .child(icone("ajustes", c.destaque_texto))
                    .child(resumo)
                    .child(icone(if self.tecnico { "menos" } else { "mais" }, c.destaque_texto).size(px(15.)))
                    .on_click(cx.listener(|j, _, _, cx| {
                        j.tecnico = !j.tecnico;
                        cx.notify();
                    })),
            )
            .when(self.tecnico, |d| d.child(self.tecnicos(cx)));
        let no_ar = self.ch.as_ref().is_some_and(|c| c.tela);
        let em_dia = self.em_dia();
        let altura = (f32::from(window.viewport_size().height) - 290.).max(240.);
        coluna()
            .w(px(660.))
            .gap(px(14.))
            .child(titulo(if no_ar { "Sua tela no ar" } else { "Mostrar tela" }))
            .child(div().id("envio").max_h(px(altura)).overflow_y_scroll().child(dentro))
            .child(
                linha()
                    .gap(px(8.))
                    .justify_end()
                    .map(|d| {
                        if !no_ar {
                            let escolher = if cfg!(windows) { "Mostrar" } else { "Escolher tela" };
                            return d
                                .child(
                                    botao("cancelar", "Cancelar", false, &c)
                                        .on_click(cx.listener(|j, _, w, cx| j.fechar(w, cx))),
                                )
                                .child(
                                    botao("ok-mostrar", escolher, true, &c)
                                        .on_click(cx.listener(|j, _, _, cx| j.mostrar(false, cx))),
                                );
                        }
                        let trocar = if cfg!(windows) { "Usar a tela marcada" } else { "Outra tela ou janela" };
                        d.child(
                            botao("outra", trocar, false, &c)
                                .on_click(cx.listener(|j, _, _, cx| j.mostrar(false, cx))),
                        )
                        .child(div().flex_1())
                        .child(
                            div()
                                .text_size(letra(13.))
                                .text_color(c.fraca)
                                .child(if em_dia { "" } else { "A tela continua no ar durante a troca." }),
                        )
                        .child(
                            botao("ok-aplicar", if em_dia { "Pronto" } else { "Aplicar" }, true, &c).on_click(cx.listener(
                                |j, _, w, cx| if j.em_dia() { j.fechar(w, cx) } else { j.mostrar(true, cx) },
                            )),
                        )
                    }),
            )
    }

    fn tecnicos(&self, cx: &mut Cx) -> impl IntoElement + use<> {
        let c = self.cores;
        let e = self.g.envio.clone();
        // Uma opção entre várias, com o nome do ajuste à esquerda.
        let ajuste = |nome: &'static str| {
            linha().gap(px(6.)).child(div().w(px(150.)).flex_none().text_color(c.suave).child(nome))
        };
        let plano = |id: &str, v: u32| match id.as_bytes()[0] {
            b'a' => guardado::plano_da_altura(v),
            b'f' => guardado::plano_dos_quadros(v),
            b't' => guardado::plano_da_taxa(v * 1000),
            _ => None,
        };
        let ficha = |id: String, rotulo: String, aqui: bool, cx: &mut Cx, f: fn(&mut Envio, u32), v: u32| {
            let falta = plano(&id, v).filter(|r| !self.tem(r)).is_some();
            botao(SharedString::from(id), rotulo, aqui, &c)
                .h(px(32.))
                .px(px(12.))
                .text_size(letra(13.))
                .when(falta, |d| d.child(pro(&c)))
                .on_click(cx.listener(move |j, _, _, cx| if falta { j.e_do_pro(cx) } else { j.envio(|e| f(e, v), cx) }))
        };
        let alturas = [720, 1080, 1440, 2160].map(|v| {
            let nome = if v == 2160 { "4K".into() } else { format!("{v}p") };
            ficha(format!("a{v}"), nome, e.altura == v, cx, |e, v| e.medida(v, e.fps), v)
        });
        let maior = if e.altura <= 720 { 60 } else { 120 };
        let quadros = [30, 60, 120]
            .into_iter()
            .filter(|v| *v <= maior)
            .map(|v| ficha(format!("f{v}"), v.to_string(), e.fps == v, cx, |e, v| e.medida(e.altura, v), v))
            .collect::<Vec<_>>();
        let taxas = [0, 3, 6, 8, 16].map(|v| {
            let nome = if v == 0 { "Automático".into() } else { format!("{v} Mbps") };
            let aqui = e.kbps.unwrap_or(0) == v * 1000;
            ficha(format!("t{v}"), nome, aqui, cx, |e, v| e.kbps = (v > 0).then_some(v * 1000), v)
        });
        let prefere = [("Movimento", 0), ("Nitidez", 1)]
            .map(|(n, v)| ficha(n.into(), n.into(), e.texto == (v == 1), cx, |e, v| e.texto = v == 1, v));
        let cursor = [("Aparece", 1), ("Não aparece", 0)]
            .map(|(n, v)| ficha(n.into(), n.into(), e.cursor == (v == 1), cx, |e, v| e.cursor = v == 1, v));
        let no_ar = self.ch.as_ref().is_some_and(|c| c.tela);
        let (quem, lento) = self.codificador.unwrap_or(("procurando", false));
        // Um só não é escolha.
        let opcoes = if self.codificadores.len() > 1 { &self.codificadores[..] } else { &[] };
        let sozinho = (!opcoes.is_empty()).then_some(("Automático", None));
        let quem_codifica: Vec<_> = sozinho
            .into_iter()
            .chain(opcoes.iter().map(|(n, e)| (*n, Some(*e))))
            .map(|(nome, e)| {
                botao(SharedString::from(format!("cod-{nome}")), nome, self.g.codificador.as_deref() == e, &c)
                    .h(px(32.))
                    .px(px(12.))
                    .text_size(letra(13.))
                    .on_click(cx.listener(move |j, _, _, cx| j.usar_codificador(e.map(Into::into), cx)))
            })
            .collect();
        coluna()
            .p(px(14.))
            .gap(px(10.))
            .rounded(canto(14.))
            .bg(c.ficha)
            .child(ajuste("Resolução").children(alturas))
            .child(ajuste("Quadros por segundo").children(quadros))
            .child(ajuste("Limite por pessoa").children(taxas))
            .child(ajuste("Quando faltar rede").children(prefere))
            .child(ajuste("Cursor do mouse").children(cursor).when(no_ar && !cfg!(windows), |d| {
                d.child(div().text_size(letra(12.)).text_color(c.fraca).child("Vale ao escolher outra tela."))
            }))
            .child(ajuste("Codifica com").flex_wrap().children(quem_codifica).child(
                div().min_w_0().text_size(letra(12.)).text_color(c.fraca).child(if lento {
                    "Sem placa compatível, o envio fica em 720p a 30 quadros.".to_owned()
                } else {
                    format!("Agora: {quem}, em H.264")
                }),
            ))
    }

    /// De onde vem o som da tela.
    fn som_da_tela(&self, cx: &mut Cx) -> impl IntoElement + use<> {
        let c = self.cores;
        let e = &self.g.envio;
        let modos = [(SomDaTela::Tudo, "Com som"), (SomDaTela::Nenhum, "Sem som")];
        let modos = modos.into_iter().map(|(m, nome)| {
            botao(nome, nome, e.som == m, &c)
                .h(px(36.))
                .flex_1()
                .on_click(cx.listener(move |j, _, _, cx| j.envio(|e| e.som = m, cx)))
        });
        // Os tirados ficam na lista mesmo calados: continuam de fora quando tocarem.
        let mut apps: Vec<(String, bool)> = self.apps.iter().map(|a| (a.clone(), true)).collect();
        apps.extend(e.fora.iter().filter(|a| !self.apps.contains(a)).map(|a| (a.clone(), false)));
        let vazio = apps.is_empty();
        let lista = apps.into_iter().enumerate().map(|(i, (nome, toca))| {
            let vai = !e.fora.contains(&nome);
            let passa = c.destaque_leve;
            linha()
                .id(("app", i))
                .h(px(42.))
                .px(px(12.))
                .gap(px(10.))
                .flex_none()
                .rounded(canto(12.))
                .bg(if vai { c.destaque_leve } else { c.ficha })
                .cursor_pointer()
                .hover(move |s| s.bg(passa))
                .child(icone(if vai { "som" } else { "surdo" }, if vai { c.destaque_texto } else { c.fraca }))
                .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(nome.clone()))
                .when(!toca, |d| d.child(div().text_size(letra(12.)).text_color(c.fraca).child("sem som agora")))
                .child(
                    linha()
                        .size(px(20.))
                        .justify_center()
                        .rounded(canto(6.))
                        .border_2()
                        .border_color(if vai { c.destaque } else { c.fraca })
                        .when(vai, |d| d.bg(c.destaque).child(icone("certo", c.no_destaque).size(px(14.)))),
                )
                .on_click(cx.listener(move |j, _, _, cx| {
                    let nome = nome.clone();
                    j.envio(
                        |e| {
                            if !e.fora.remove(&nome) {
                                e.fora.insert(nome);
                            }
                        },
                        cx,
                    )
                }))
        });
        coluna()
            .gap(px(8.))
            .child(linha().justify_between().gap(px(10.)).child(secao("Som", &c)).children(self.som_no_ar().map(|s| {
                let calada = s == "nenhum";
                linha()
                    .min_w_0()
                    .gap(px(6.))
                    .text_size(letra(13.))
                    .text_color(if calada { c.fraca } else { c.destaque_texto })
                    .child(icone(if calada { "surdo" } else { "som" }, if calada { c.fraca } else { c.destaque_texto }).size(px(15.)))
                    .child(div().min_w_0().truncate().child(if calada {
                        "A sala não ouve o seu computador".to_owned()
                    } else {
                        format!("A sala ouve agora: {s}")
                    }))
            })))
            .child(linha().gap(px(6.)).children(modos))
            .map(|d| match e.som {
                SomDaTela::Tudo => d
                    .child(div().text_size(letra(13.)).text_color(c.fraca).child(if vazio {
                        "Vai tudo o que tocar aqui. Quando um app fizer som, ele aparece nesta lista e você pode tirar."
                    } else {
                        "Vai tudo o que toca aqui. Desmarque o app que a sala não deve ouvir. A voz da chamada nunca vai."
                    }))
                    .child(coluna().gap(px(4.)).children(lista)),
                SomDaTela::Nenhum => d,
            })
    }

    #[cfg(windows)]
    fn lista_de_telas(&self, cx: &mut Cx) -> impl IntoElement + use<> {
        let c = self.cores;
        coluna()
            .id("alvos")
            .max_h(px(220.))
            .gap(px(4.))
            .overflow_y_scroll()
            .children(self.alvos.iter().enumerate().map(|(i, (nome, _))| {
                let aqui = i == self.alvo;
                linha()
                    .id(("alvo", i))
                    .h(px(38.))
                    .px(px(12.))
                    .gap(px(10.))
                    .flex_none()
                    .rounded(canto(10.))
                    .cursor_pointer()
                    .bg(if aqui { c.destaque_leve } else { c.ficha })
                    .child(icone("tela", if aqui { c.destaque_texto } else { c.fraca }))
                    .child(div().flex_1().min_w_0().truncate().child(nome.clone()))
                    .on_click(cx.listener(move |j, _, _, cx| {
                        j.alvo = i;
                        cx.notify();
                    }))
            }))
    }
}

/// Em que pé está a imagem, em uma frase, e se está tudo bem.
fn como_chega(s: &Saude) -> (&'static str, bool) {
    match s.lado {
        Lado::Bem => ("A imagem está chegando bem.", true),
        Lado::Rede => ("Pedaços da imagem se perdem no caminho: é a internet, a sua ou a dessa pessoa.", false),
        Lado::Envio => (
            "Chega tudo o que essa pessoa manda, mas ela manda pouco: tela parada, ajustes dela, ou a internet ou o \
             computador dela no limite.",
            false,
        ),
        Lado::Aqui => ("Chega tudo, mas este computador não está conseguindo mostrar no mesmo ritmo.", false),
        Lado::Nada => ("Nada está chegando dessa pessoa agora.", false),
    }
}

fn numeros_da_imagem(s: &Saude) -> String {
    let mbps = format!("{:.1}", s.mbps).replace('.', ",");
    format!("{}p · {:.0} quadros por segundo · {mbps} Mbps · {}", s.altura, s.quadros, contar(s.faltas as usize, "falha", "falhas"))
}

/// Marca o que é do plano pago do Go Live.
fn pro(c: &Cores) -> Div {
    div()
        .px(px(5.))
        .rounded(canto(5.))
        .bg(c.destaque_leve)
        .text_color(c.destaque_texto)
        .text_size(letra(10.))
        .font_weight(FontWeight::SEMIBOLD)
        .child("PRO")
}

/// O quadro de agora, inteiro e sem esticar.
fn img_do_video(v: &Entity<Video>, window: &mut Window, cx: &mut App) -> AnyElement {
    match v.update(cx, |v, _| v.atual(window)) {
        Some(q) => img(q).size_full().object_fit(ObjectFit::Contain).into_any_element(),
        None => div().into_any_element(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_grade_escolhe_os_quadros_maiores() {
        assert_eq!(colunas_para(1, 900., 500.), 1);
        assert_eq!(colunas_para(2, 900., 500.), 2);
        assert_eq!(colunas_para(2, 600., 900.), 1, "em pé, uma tela sobre a outra");
        assert_eq!(colunas_para(4, 900., 500.), 2);
        assert_eq!(colunas_para(9, 900., 500.), 3);
    }

    #[test]
    fn nome_de_cada_transmissao() {
        let n = |c| nome_do_canal(c);
        assert_eq!(n("screen").as_deref(), Some("Tela"));
        assert_eq!(n("screen10").as_deref(), Some("Tela 10"));
        assert_eq!(n("camera2").as_deref(), Some("Câmera 2"));
        assert_eq!((n("file1").as_deref(), n("file2").as_deref()), (Some("Arquivo"), Some("Arquivo 2")));
        assert_eq!((n("mic"), n("camera")), (None, None));
    }
}
