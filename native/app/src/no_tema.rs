//! A ponte entre o código de um tema e a janela: o que ele vê, o que um clique dele faz e como a descrição vira
//! desenho. A faixa do Go Live original fica fora daqui: nada do tema chega nela.

use crate::{
    janela::{Dialogo, Janela, Pagina, SITE, Salas},
    roteiro::{self, Acao, Figura, Movimento, No, Pacote, Recorte, Roteiro, Tipo, Visual},
    sala::{Conexao, EU},
    sons::Som,
    telas::{self, Cx, Lugar, botao, caixa, dica, lugares, rosto_com},
    temas::{self, estilo},
};
use gpui::{
    Animation, AnimationExt, AnyElement, AppContext, AsyncApp, Background, Bounds, ClickEvent, Context, Div, Hsla, InteractiveElement,
    IntoElement, MouseButton, ObjectFit, ParentElement, PathBuilder, Pixels, Refineable, SharedString, Stateful,
    StatefulInteractiveElement, Styled, StyledImage, Transformation, WeakEntity, Window, canvas, div, img, percentage, point,
    px, svg,
};
use motor::links;
use serde_json::{Value, json};
use std::{collections::HashMap, time::Duration};

/// O começo da conversa continua no site.
const MENSAGENS: usize = 100;
const MEMORIA_MAX: usize = 100;
/// Um tema que põe a mesma peça mil vezes não derruba o app.
const PECAS_MAX: usize = 60;

/// Tudo o que a janela guarda para o tema com código.
#[derive(Default)]
pub struct DoTema {
    pub roteiro: Option<Roteiro>,
    /// De qual tema é o roteiro. Vazio pede para ler de novo.
    pub de: Option<String>,
    vez: usize,
    memoria: serde_json::Map<String, Value>,
    /// As partes que estão sendo desenhadas: dentro de `lateral`, `peca("lateral")` é a do app.
    dentro: Vec<&'static str>,
    pecas: usize,
    fontes: Vec<u64>,
}

fn hora(ts: Option<u64>) -> String {
    let t = match ts {
        Some(ms) => jiff::Timestamp::from_millisecond(ms as i64).unwrap_or_default().to_zoned(jiff::tz::TimeZone::system()),
        None => jiff::Zoned::now(),
    };
    t.strftime("%H:%M").to_string()
}

fn sala_em(codigo: &str) -> Value {
    json!({"codigo": codigo, "nome": links::nome_da_sala(codigo)})
}

impl Janela {
    // --- ler e trocar ---

    /// Lê o código do tema em uso, se ele tiver. O de antes continua na tela até o novo ficar pronto.
    pub fn vestir_codigo(&mut self, cx: &mut Context<Self>) {
        if let Some(r) = &mut self.do_tema.roteiro {
            r.sujar();
        }
        let id = self.g.tema.clone().filter(|id| self.temas.iter().any(|(i, _)| i == id));
        let pasta = id.as_ref().and_then(|id| temas::pasta_de(&self.pasta, id));
        let quer = id.filter(|_| pasta.is_some());
        if quer == self.do_tema.de {
            return;
        }
        // O que ainda estiver sendo lido é de um tema que não vale mais.
        self.do_tema.vez += 1;
        let Some(pasta) = pasta else {
            self.trocar_roteiro(None, cx);
            self.do_tema.memoria.clear();
            self.do_tema.de = None;
            return;
        };
        self.do_tema.de = quer;
        let vez = self.do_tema.vez;
        let p = pasta.clone();
        let le = cx.background_spawn(async move { Pacote::ler(&p) });
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            let r = le.await;
            let _ = j.update(cx, |j, cx| {
                if j.do_tema.vez != vez {
                    return;
                }
                let pacote = r.unwrap_or_else(|e| Pacote { avisos: vec![format!("{e:#}")], ..Default::default() });
                j.trocar_roteiro(Some(pacote), cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn trocar_roteiro(&mut self, p: Option<Pacote>, cx: &mut Context<Self>) {
        let novo = p.map(|mut p| {
            for f in std::mem::take(&mut p.fontes) {
                use std::hash::{Hash, Hasher};
                let mut h = std::hash::DefaultHasher::new();
                f.hash(&mut h);
                // Uma fonte entra uma vez só: cada gravação do código passa por aqui.
                if !self.do_tema.fontes.contains(&h.finish()) {
                    self.do_tema.fontes.push(h.finish());
                    if let Err(e) = cx.text_system().add_fonts(vec![f.into()]) {
                        p.avisos.push(format!("uma fonte não abriu: {e:#}"));
                    }
                }
            }
            roteiro::por_icones(std::mem::take(&mut p.icones));
            Roteiro::novo(p)
        });
        if novo.is_none() {
            roteiro::por_icones(HashMap::new());
        }
        if let Some(velho) = std::mem::replace(&mut self.do_tema.roteiro, novo) {
            for f in velho.figuras.into_values() {
                if let Figura::Pronta(i) = f {
                    cx.drop_image(i, None);
                }
            }
        }
    }

    /// Com o editor aberto a interface é a do app: é nela que o editor está.
    fn com_codigo(&self) -> bool {
        self.do_tema.roteiro.is_some() && self.editor.is_none()
    }

    pub fn erro_do_tema(&self) -> Option<String> {
        self.do_tema.roteiro.as_ref().filter(|r| !r.erros.is_empty() && self.editor.is_none()).map(|r| r.erros[0].clone())
    }

    pub fn copiar_erros_do_tema(&mut self, cx: &mut Context<Self>) {
        if let Some(r) = &self.do_tema.roteiro {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(r.conta()));
            self.recado("Erros copiados. Cole na IA que fez o tema.", cx);
        }
    }

    // --- o que o código vê ---

    /// Chame no começo de cada desenho da janela.
    pub fn olhar_para_o_tema(&mut self, moldura: bool, window: &Window, cx: &mut Context<Self>) {
        self.do_tema.pecas = 0;
        self.do_tema.dentro.clear();
        if !self.com_codigo() {
            return;
        }
        let g = self.estado_do_tema(moldura, window, cx);
        let pasta = self.do_tema.de.as_ref().and_then(|id| temas::pasta_de(&self.pasta, id));
        let Some(r) = &mut self.do_tema.roteiro else { return };
        r.ver(g);
        let conta = r.conta();
        // Só ao mudar: quem escreve o tema olha este arquivo.
        if r.contado.as_ref() != Some(&conta) {
            if let Some(p) = pasta
                && let Err(e) = std::fs::write(p.join(roteiro::ERROS), &conta)
            {
                motor::anota!("erros do tema: {e}");
            }
            r.contado = Some(conta);
        }
    }

    fn estado_do_tema(&self, moldura: bool, window: &Window, cx: &Context<Self>) -> Value {
        let texto = |c: &gpui::Entity<crate::campo::Campo>| c.read(cx).texto();
        let nova = texto(&self.campos.sala);
        let codigo = match (self.g.publica, links::sala_publica(&nova)) {
            (true, s) if s.is_empty() => "nome-da-sala".into(),
            (true, s) => s,
            (false, _) => format!("{}000000", links::sala_privada(&nova)),
        };
        let (salas, como) = match &self.salas {
            Salas::Buscando => (vec![], "buscando"),
            Salas::SemConexao => (vec![], "sem_conexao"),
            Salas::Prontas(l) => (
                l.iter()
                    .take(300)
                    .map(|s| {
                        json!({
                            "codigo": s.codigo, "nome": links::nome_da_sala(&s.codigo), "descricao": s.descricao, "pessoas": s.pessoas,
                            "telas": s.telas, "favorita": self.g.favoritas.contains(&s.codigo),
                        })
                    })
                    .collect(),
                "prontas",
            ),
        };
        let recentes: Vec<_> = self
            .g
            .recentes
            .iter()
            .take(30)
            .map(|r| json!({"codigo": r.sala, "nome": links::nome_da_sala(&r.sala), "quando": telas::ha_quanto(r.quando)}))
            .collect();
        let v = window.viewport_size();
        json!({
            "versao": env!("CARGO_PKG_VERSION"),
            "pagina": match self.pagina {
                Pagina::Chamada if self.ch.is_some() => "chamada",
                Pagina::Ajustes => "ajustes",
                _ => "inicio",
            },
            "largura": f32::from(v.width) as i64,
            "altura": f32::from(v.height) as i64,
            "moldura": moldura,
            "escuro": self.escuro,
            "hora": hora(None),
            "lateral_curta": self.g.lateral_curta,
            "eu": {"nome": self.nome(), "conta": self.conta.is_some()},
            "busca": texto(&self.campos.busca),
            "nova": {"nome": nova, "publica": self.g.publica, "codigo": codigo},
            "mic_ao_entrar": self.g.mic_ao_entrar,
            "salas": salas,
            "salas_estado": como,
            "favoritas": self.g.favoritas.iter().map(|s| sala_em(s)).collect::<Vec<_>>(),
            "recentes": recentes,
            "recado": self.recado.as_ref().map(|r| r.to_string()),
            "atualizacao": match &self.versao {
                crate::atualizar::Versao::Pronta(v) => json!({"versao": v, "acao": self.acao_de_atualizar()}),
                crate::atualizar::Versao::AMao(v) => json!({"versao": v, "acao": "Baixar"}),
                _ => Value::Null,
            },
            "memoria": self.do_tema.memoria,
            "chamada": self.chamada_para_o_tema(cx),
        })
    }

    fn chamada_para_o_tema(&self, cx: &Context<Self>) -> Value {
        let Some(ch) = &self.ch else { return Value::Null };
        let nome = self.nome();
        let todos = lugares(ch, &nome, self.g.previa);
        let grande = telas::grande(ch, &todos);
        let mut pessoas = vec![json!({"id": "eu", "nome": nome, "eu": true, "mic": ch.mic, "fala": false, "tela": ch.tela, "camera": false})];
        pessoas.extend(ch.pessoas.iter().map(|p| {
            json!({"id": p.id, "nome": p.name, "eu": false, "mic": p.mic, "fala": ch.falando.contains(&p.id), "tela": p.screen, "camera": p.camera})
        }));
        let mut de = "";
        let mensagens: Vec<_> = ch.conversa[ch.conversa.len().saturating_sub(MENSAGENS)..]
            .iter()
            .map(|m| {
                let junto = de == m.de;
                de = &m.de;
                json!({"nome": m.nome, "eu": m.de == ch.eu, "texto": m.texto, "anexos": m.anexos, "hora": hora(Some(m.ts)), "junto": junto})
            })
            .collect();
        json!({
            "sala": ch.sala,
            "nome": links::nome_da_sala(&ch.sala),
            "entrou": !ch.eu.is_empty(),
            "voltando": ch.conexao == Some(Conexao::Voltando),
            "favorita": self.g.favoritas.contains(&ch.sala),
            "mic": ch.mic,
            "vozes": !ch.surdo,
            "tela": ch.tela,
            "escolhendo": ch.escolhendo,
            "previa": self.g.previa,
            "grade": ch.grade,
            "so_telas": self.g.so_transmissoes,
            "conversa_aberta": ch.conversa_aberta,
            "nao_lidas": ch.nao_lidas,
            "escrevendo": self.campos.mensagem.read(cx).texto(),
            "pessoas": pessoas,
            "quadros": todos.iter().enumerate().map(|(i, l)| self.quadro_para_o_tema(l, grande == Some(i))).collect::<Vec<_>>(),
            "fechadas": ch.fechadas.iter().filter_map(|(id, canal)| {
                let p = ch.pessoas.iter().find(|p| p.id == *id)?;
                Some(json!({"id": id, "canal": canal, "rotulo": format!("{} de {}", telas::nome_do_canal(canal)?, p.name)}))
            }).collect::<Vec<_>>(),
            "mensagens": mensagens,
        })
    }

    fn quadro_para_o_tema(&self, l: &Lugar, grande: bool) -> Value {
        let som = l.som().filter(|_| !l.eu).map(|canal| self.som_de(&l.id, canal));
        json!({
            "id": l.id, "canal": l.canal, "nome": l.nome, "rotulo": l.rotulo(), "eu": l.eu, "imagem": l.imagem(), "mic": l.mic, "fala": l.fala,
            "mudo": som.is_some_and(|s| s.vale() == 0.), "volume": som.map(|s| (s.volume * 100.).round() as i64), "grande": grande,
        })
    }

    // --- o que um clique faz ---

    fn conhece(&self, sala: &str) -> bool {
        self.g.favoritas.iter().any(|s| s == sala)
            || self.g.recentes.iter().any(|r| r.sala == sala)
            || matches!(&self.salas, Salas::Prontas(l) if l.iter().any(|s| s.codigo == sala))
            || self.ch.as_ref().is_some_and(|c| c.sala == sala)
    }

    fn agir(&mut self, a: &Acao, window: &mut Window, cx: &mut Cx) {
        let (um, dois) = (a.texto(0).to_owned(), a.texto(1).to_owned());
        let canal = motor::receptor::canal(&dois);
        let em_sala = self.ch.is_some();
        match &*a.nome {
            "ir" => match &*um {
                "inicio" => self.ir(Pagina::Inicio, cx),
                "ajustes" => self.ir(Pagina::Ajustes, cx),
                "chamada" if em_sala => self.ir(Pagina::Chamada, cx),
                _ => {}
            },
            // Um botão disfarçado não leva ninguém para a sala de um estranho.
            "entrar" if self.conhece(&um) => self.entrar_ou_voltar(um, cx),
            "entrar_digitado" => self.entrar_do_campo(window, cx),
            "criar_sala" => self.criar_sala(window, cx),
            "sala_rapida" => self.nova_sala(false, cx),
            "mostrar_minha_tela" => self.nova_sala(true, cx),
            "sala_publica" => self.trocar_tipo(true, cx),
            "sala_privada" => self.trocar_tipo(false, cx),
            "mic_ao_entrar" => self.trocar_mic_ao_entrar(cx),
            "favoritar" if self.conhece(&um) => self.favoritar(&um, cx),
            "esquecer" => self.esquecer(Some(&*um).filter(|s| !s.is_empty()), cx),
            "copiar_link" => {
                if let Some(s) = self.ch.as_ref().map(|c| c.sala.clone()) {
                    self.copiar_link(&s, cx);
                }
            }
            "mic" if em_sala => self.trocar_mic(cx),
            "vozes" if em_sala => self.trocar_surdo(cx),
            "tela" => self.botao_tela(cx),
            "trocar_tela" => self.trocar_tela(cx),
            "ajustar_tela" if self.ch.as_ref().is_some_and(|c| c.tela) => self.abrir_mostrar(cx),
            "previa" => self.ver_previa(!self.g.previa, cx),
            "conversa" if em_sala => self.trocar_conversa(window, cx),
            "enviar" if em_sala => self.dizer(cx),
            "grade" => self.trocar_grade(cx),
            "so_telas" => self.trocar_so_transmissoes(cx),
            "tela_cheia" => self.tela_cheia(window, cx),
            "sair" if em_sala => self.sair(cx),
            "focar" => {
                if let Some(c) = canal {
                    self.focar(um, c, cx);
                }
            }
            "fechar_quadro" => {
                if let Some(c) = canal.filter(|_| um != EU) {
                    self.trocar_transmissao(&um, c, cx);
                }
            }
            "mudo" => {
                if let Some(c) = canal {
                    // A câmera fala pela voz da pessoa.
                    self.trocar_mudo(&um, if c == "camera" { "mic" } else { c }, cx);
                }
            }
            "volume" if self.ch.as_ref().is_some_and(|c| c.pessoas.iter().any(|p| p.id == um)) => {
                self.dialogo = Some(Dialogo::Volume(um));
            }
            "encolher_lateral" => self.trocar_lateral(cx),
            "claro_escuro" => self.trocar_tema(!self.escuro, cx),
            "tema_padrao" => self.tema_padrao(cx),
            "perfil" if self.conta.is_some() => self.editar_perfil(cx),
            "perfil" => self.ir(Pagina::Ajustes, cx),
            "pro" => crate::pacote::abrir(&format!("{SITE}/pro"), cx),
            "atualizar" => self.atualizar_agora(cx),
            "guardar" => self.lembrar(&um, a.args.get(1).cloned().unwrap_or(Value::Null)),
            "alternar" => {
                let v = self.do_tema.memoria.get(&um).and_then(Value::as_bool).unwrap_or(false);
                self.lembrar(&um, (!v).into());
            }
            "minimizar" => window.minimize_window(),
            "maximizar" => window.zoom_window(),
            "fechar_janela" => window.remove_window(),
            _ => {}
        }
        cx.notify();
    }

    fn lembrar(&mut self, k: &str, v: Value) {
        let m = &mut self.do_tema.memoria;
        if !k.is_empty() && (m.len() < MEMORIA_MAX || m.contains_key(k)) {
            m.insert(k.chars().take(60).collect(), v);
        }
    }

    // --- o desenho ---

    /// Uma parte da janela pelo código do tema. Vazio quando ele não a refaz ou errou: vale a do app.
    pub fn parte(&mut self, nome: &'static str, arg: Option<Value>, window: &mut Window, cx: &mut Cx) -> Option<AnyElement> {
        if !self.com_codigo() || self.do_tema.dentro.contains(&nome) {
            return None;
        }
        let cores = self.cores;
        let n = self.do_tema.roteiro.as_mut()?.desenhar(nome, arg.as_ref(), &cores)?;
        self.do_tema.dentro.push(nome);
        // Dois quadros são a mesma parte: o nome de quem está dentro separa os dois.
        let de_quem = arg.map(|a| format!("{}{}", a["id"], a["canal"])).unwrap_or_default();
        let e = self.pintar_no(&n, format!("tema-{nome}{de_quem}"), None, window, cx);
        self.do_tema.dentro.pop();
        Some(e)
    }

    fn peca(&mut self, nome: &str, window: &mut Window, cx: &mut Cx) -> Option<AnyElement> {
        self.do_tema.pecas += 1;
        if self.do_tema.pecas > PECAS_MAX {
            return None;
        }
        let em_sala = self.ch.is_some();
        let nome = roteiro::PARTES.iter().chain(roteiro::PEDACOS).find(|(n, _)| *n == nome)?.0;
        if let Some(e) = self.parte(nome, None, window, cx) {
            return Some(e);
        }
        let ja = self.do_tema.dentro.len();
        self.do_tema.dentro.push(nome);
        let e = self.peca_do_app(nome, em_sala, window, cx);
        self.do_tema.dentro.truncate(ja);
        e
    }

    fn pintar_no(&mut self, n: &No, id: String, grupo: Option<&SharedString>, window: &mut Window, cx: &mut Cx) -> AnyElement {
        let v = &n.v;
        let id = v.id.as_ref().map_or(id, |i| format!("tema-id-{i}"));
        let chave = SharedString::from(id.clone());
        let c = self.cores;
        let vazio = Default::default();
        let mut d: Stateful<Div> = match &n.tipo {
            Tipo::Botao(t) => botao(chave.clone(), t.clone(), v.cheio, &c),
            Tipo::Campo(nome) => {
                let campo = match &**nome {
                    "busca" => &self.campos.busca,
                    "sala" => &self.campos.sala,
                    "nome" => &self.campos.nome,
                    _ => &self.campos.mensagem,
                };
                caixa(campo, &c).min_w_0().id(chave.clone())
            }
            _ => div().id(chave.clone()),
        };
        let grande = v.lado.unwrap_or(match n.tipo {
            Tipo::Icone(_) => 19.,
            _ => 40.,
        });
        // O que é só um desenho tem o tamanho dele.
        if matches!(n.tipo, Tipo::Icone(_) | Tipo::Foto(_) | Tipo::Bicho(_)) {
            d = d.size(px(grande)).flex_none();
        }
        d.style().refine(&v.refino);
        // Cada caixa que muda sob o mouse é o grupo da própria forma.
        let meu = SharedString::from(format!("g-{id}"));
        let grupo_dos_filhos = if v.grupo { Some(&meu) } else { grupo };
        if v.grupo || v.recorte.is_some() {
            d = d.group(meu.clone());
        }
        if let Some(p) = &v.passa {
            let r = p.refino.clone();
            d = d.hover(move |mut s| {
                s.refine(&r);
                s
            });
        }
        if let (Some(p), Some(g)) = (&v.passa_grupo, grupo) {
            let r = p.refino.clone();
            d = d.group_hover(g.clone(), move |mut s| {
                s.refine(&r);
                s
            });
        }
        if let Some(p) = &v.aperta {
            let r = p.refino.clone();
            d = d.active(move |mut s| {
                s.refine(&r);
                s
            });
        }
        if let Some(r) = &v.recorte {
            let largura = v.borda_largura;
            let forma = |v: &Visual, base: &Visual| {
                let fundo = v.fundo.or(base.fundo);
                recortada(r.clone(), fundo, v.borda.or(base.borda), largura)
            };
            let muda = v.passa.as_deref().filter(|p| p.fundo.is_some() || p.borda.is_some());
            d = d.child(div().absolute().inset_0().child(forma(v, &vazio)));
            d = d.children(muda.map(|p| {
                div().absolute().inset_0().invisible().group_hover(meu.clone(), |s| s.visible()).child(forma(p, v))
            }));
        }
        match v.rola {
            (true, true) => d = d.overflow_scroll(),
            (true, false) => d = d.overflow_x_scroll(),
            (false, true) => d = d.overflow_y_scroll(),
            _ => {}
        }
        if let (true, Some(ch)) = (v.no_fim, &self.ch) {
            d = d.track_scroll(&ch.rolagem);
        }
        if let Some(t) = &v.dica {
            d = d.tooltip(dica(t.clone(), &c));
        }
        if v.arrasta {
            d = d.on_mouse_down(MouseButton::Left, |e, w, _| if e.click_count == 2 { w.zoom_window() } else { w.start_window_move() });
        }
        if !v.clique.is_empty() || !v.duplo.is_empty() {
            let (um, dois) = (v.clique.clone(), v.duplo.clone());
            d = d.cursor_pointer().on_click(cx.listener(move |j, e: &ClickEvent, w, cx| {
                cx.stop_propagation();
                for a in if e.click_count() == 2 && !dois.is_empty() { &dois } else { &um } {
                    j.agir(a, w, cx);
                }
            }));
        }
        if !v.direito.is_empty() {
            let l = v.direito.clone();
            d = d.on_mouse_down(MouseButton::Right, cx.listener(move |j, _, w, cx| {
                cx.stop_propagation();
                l.iter().for_each(|a| j.agir(a, w, cx));
            }));
        }
        let anda = v.anima.filter(|(m, _)| estilo(|e| e.movimento) > 0. && (!m.sem_fim() || window.is_window_active()));
        let d = match &n.tipo {
            Tipo::Caixa | Tipo::Botao(_) | Tipo::Campo(_) => d,
            Tipo::Texto(t) => d.child(t.clone()),
            Tipo::Icone(nome) => {
                let cor = v.cor.unwrap_or(c.suave);
                let mut s = match roteiro::icone(nome) {
                    Some(b) => svg().data(&b),
                    None => svg().path(nome.clone()),
                }
                .size_full()
                .text_color(cor);
                // Sob o mouse, a cor vem de quem mudou: a do próprio ícone ou a do grupo.
                if let Some(p) = v.passa.as_ref().and_then(|p| p.cor) {
                    s = s.hover(move |s| s.text_color(p));
                }
                if let (Some(p), Some(g)) = (v.passa_grupo.as_ref().and_then(|p| p.cor), grupo) {
                    s = s.group_hover(g.clone(), move |s| s.text_color(p));
                }
                match anda {
                    Some((Movimento::Gira, ms)) => d.child(s.with_animation(
                        SharedString::from(format!("{id}-gira")),
                        Animation::new(temas::dura(ms)).repeat().with_max_fps(30.),
                        |s, t| s.with_transformation(Transformation::rotate(percentage(t))),
                    )),
                    _ => d.child(s),
                }
            }
            Tipo::Imagem(nome) => {
                let como = match v.ajuste {
                    Some(ObjectFit::Fill) => ObjectFit::Fill,
                    Some(ObjectFit::Contain) => ObjectFit::Contain,
                    _ => ObjectFit::Cover,
                };
                let canto = px(v.cantos.unwrap_or(0.));
                let figura = match self.do_tema.roteiro.as_ref().and_then(|r| r.figuras.get(nome)) {
                    Some(Figura::Pronta(i)) => Some(img(i.clone())),
                    Some(Figura::Svg(i)) => Some(img(i.clone())),
                    None => None,
                };
                // Com a altura decidida de fora, a proporção da imagem não pode esticar a caixa.
                let lados = &v.refino.inset;
                let presa = lados.top.is_some() && lados.bottom.is_some();
                d.children(figura.map(|i| {
                    let i = i.size_full().rounded(canto).object_fit(como);
                    if presa { i.absolute().inset_0() } else { i }
                }))
            }
            Tipo::Foto(quem) => {
                let p = self.ch.as_ref().and_then(|ch| ch.pessoas.iter().find(|p| p.id == *quem)).map(|p| (p.name.clone(), p.foto.clone()));
                let eu = quem == "eu" || quem == EU || self.ch.as_ref().is_some_and(|c| c.eu == *quem);
                let (nome, foto) = match p {
                    Some((n, f)) if !eu => (n, self.foto(f.as_deref())),
                    _ => (self.nome(), self.minha_foto()),
                };
                d.child(rosto_com(foto, &nome, grande, px(v.cantos.unwrap_or(grande * 0.33)), &c))
            }
            Tipo::Bicho(nome) => d.child(rosto_com(None, nome, grande, px(v.cantos.unwrap_or(grande * 0.33)), &c)),
            Tipo::Quadro(quem, canal) => match self.lugar(quem, canal) {
                Some((l, destaque)) => {
                    let q = self.quadro_ou_do_tema(l, destaque, window, cx);
                    d.child(q)
                }
                None => d,
            },
            Tipo::Video(quem, canal) => match self.lugar(quem, canal) {
                Some((l, _)) => {
                    let canto = v.cantos.unwrap_or(0.);
                    d.flex().items_center().justify_center().overflow_hidden().rounded(px(canto)).children(self.so_a_imagem(&l, window, cx))
                }
                None => d,
            },
            Tipo::Peca(nome) => {
                let e = self.peca(&nome.clone(), window, cx);
                d.children(e)
            }
        };
        let filhos: Vec<_> =
            n.filhos.iter().enumerate().map(|(i, f)| self.pintar_no(f, format!("{id}.{i}"), grupo_dos_filhos, window, cx)).collect();
        let d = d.children(filhos);
        match anda {
            Some((m, ms)) if m != Movimento::Gira => {
                let a = Animation::new(temas::dura(ms));
                let a = if m.sem_fim() { a.repeat().with_max_fps(30.) } else { a.with_easing(telas::suave) };
                let base = v.refino.opacity.unwrap_or(1.);
                d.with_animation(SharedString::from(format!("{id}-anima")), a, move |d, t| mover(d, m, t, base)).into_any_element()
            }
            _ => d.into_any_element(),
        }
    }

    fn lugar(&self, id: &str, canal: &str) -> Option<(Lugar, bool)> {
        let ch = self.ch.as_ref()?;
        let todos = lugares(ch, &self.nome(), self.g.previa);
        let g = telas::grande(ch, &todos);
        let i = todos.iter().position(|l| l.id == id && l.canal == canal)?;
        Some((todos[i].clone(), g == Some(i)))
    }

    /// Um quadro pronto, com o código do tema se ele refizer os quadros.
    pub fn quadro_ou_do_tema(&mut self, l: Lugar, grande: bool, window: &mut Window, cx: &mut Cx) -> AnyElement {
        if l.imagem() {
            self.mostrando.insert((l.id.clone(), l.canal));
        }
        let q = self.do_tema.roteiro.is_some().then(|| self.quadro_para_o_tema(&l, grande));
        if !self.cheia
            && q.is_some()
            && let Some(e) = self.parte("quadro", q, window, cx)
        {
            return div().size_full().child(e).into_any_element();
        }
        self.quadro(l, grande, window, cx).into_any_element()
    }

    pub fn tema_padrao(&mut self, cx: &mut Context<Self>) {
        self.som(Som::Toque);
        self.usar_tema(None, cx);
    }

    /// Um minuto virou: temas com relógio desenham de novo.
    pub fn virou_o_minuto(&mut self, cx: &mut Context<Self>) {
        if self.com_codigo() && self.aberta {
            cx.notify();
        }
    }

    /// O app caiu com um tema com código: ele fica de fora até a pessoa escolher de novo.
    pub fn largar_codigo(&mut self, cx: &mut Context<Self>) -> bool {
        let tinha = self.g.tema.as_ref().is_some_and(|t| temas::pasta_de(&self.pasta, t).is_some());
        if tinha {
            self.usar_tema(None, cx);
        }
        tinha
    }
}

fn mover(d: Stateful<Div>, m: Movimento, t: f32, base: f32) -> Stateful<Div> {
    let onda = (t * std::f32::consts::TAU).sin();
    // `relative` com deslocamento não empurra os vizinhos; quem já é solto só muda a opacidade.
    let anda = |d: Stateful<Div>, x: f32, y: f32| {
        let solto = { let mut d = d; let p = d.style().position; (d, p == Some(gpui::Position::Absolute)) };
        if solto.1 { solto.0 } else { solto.0.left(px(x)).top(px(y)) }
    };
    match m {
        Movimento::Aparece => d.opacity(t * base),
        Movimento::Sobe => anda(d.opacity(t * base), 0., (1. - t) * 18.),
        Movimento::Desce => anda(d.opacity(t * base), 0., (t - 1.) * 18.),
        Movimento::DaEsquerda => anda(d.opacity(t * base), (t - 1.) * 24., 0.),
        Movimento::DaDireita => anda(d.opacity(t * base), (1. - t) * 24., 0.),
        Movimento::Pulsa => d.opacity(base * (0.725 + 0.275 * onda)),
        Movimento::Pisca => d.opacity(if t < 0.5 { base } else { 0. }),
        // Quieto quase sempre, com um tranco curto.
        Movimento::Treme if t < 0.9 => d,
        Movimento::Treme => anda(d.opacity(base * 0.8), if (t * 100.) as u32 % 2 == 0 { -3. } else { 3. }, 0.),
        Movimento::Gira => d,
    }
}

fn pontos(r: &Recorte, b: Bounds<Pixels>, dentro: f32) -> Vec<gpui::Point<Pixels>> {
    let (w, h) = (f32::from(b.size.width) - 2. * dentro, f32::from(b.size.height) - 2. * dentro);
    let p = |x: f32, y: f32| point(b.left() + px(x + dentro), b.top() + px(y + dentro));
    match r {
        Recorte::Pontos(l) => l.iter().map(|(x, y)| p(x * w, y * h)).collect(),
        Recorte::Cantos(c) => {
            let [a, e, f, g] = c.map(|n| n.min(w.max(0.) / 2.).min(h.max(0.)));
            let mut l = vec![p(a, 0.), p(w - e, 0.), p(w, e), p(w, h - f), p(w - f, h), p(g, h), p(0., h - g), p(0., a)];
            l.dedup();
            l
        }
    }
}

/// Uma caixa com cantos cortados ou com a forma que o tema quiser.
fn recortada(r: Recorte, fundo: Option<Background>, borda: Option<Hsla>, largura: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            if f32::from(b.size.width) < 1. || f32::from(b.size.height) < 1. {
                return;
            }
            if let Some(f) = fundo {
                let mut p = PathBuilder::fill();
                p.add_polygon(&pontos(&r, b, 0.), true);
                if let Ok(p) = p.build() {
                    window.paint_path(p, f);
                }
            }
            if let Some(c) = borda.filter(|_| largura > 0.) {
                let mut p = PathBuilder::stroke(px(largura));
                p.add_polygon(&pontos(&r, b, largura / 2.), true);
                if let Ok(p) = p.build() {
                    window.paint_path(p, c);
                }
            }
        },
    )
    .size_full()
}

pub const MINUTO: Duration = Duration::from_secs(60);
