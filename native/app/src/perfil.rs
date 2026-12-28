//! O perfil da conta do Go Live e as fotos das pessoas.

use crate::{
    guardado::Conta,
    janela::{Dialogo, Janela},
    sala::Pedido,
};
use anyhow::{Context as _, Result, ensure};
use gpui::{AppContext, AsyncApp, Context, PathPromptOptions, RenderImage, WeakEntity};
use motor::api::{Fotos, Mudanca, Perfil, endereco_da_foto};
use std::{io::Cursor, path::Path, sync::Arc};

/// As fotos aparecem em até 160 pontos; inteiras ocupariam megabytes cada uma.
const LADO: u32 = 256;
/// O tamanho em que o site guarda.
const LADO_ENVIADA: u32 = 512;
const FOTO_MAX: u64 = 20 << 20;
const GIF_MAX: usize = 5 << 20;
pub const NOME_MAX: usize = 24;
pub const BIO_MAX: usize = 300;
pub const USUARIO_MAX: usize = 20;

/// O que está sendo mudado no diálogo do perfil.
#[derive(Default)]
pub struct Editando {
    pub antes: Perfil,
    pub fotos: Fotos,
    /// Vazio: a foto fica como está.
    pub foto: Option<Option<String>>,
    /// A foto escolhida no computador, para mostrar antes de enviar.
    pub minha: Option<Arc<RenderImage>>,
    pub salvando: bool,
    pub erro: Option<String>,
}

pub fn abrir_imagem(b: &[u8]) -> Result<image::DynamicImage> {
    let mut r = image::ImageReader::new(Cursor::new(b)).with_guessed_format()?;
    // Uma imagem pequena no disco pode pedir gigabytes ao abrir.
    let mut l = image::Limits::default();
    (l.max_image_width, l.max_image_height, l.max_alloc) = (Some(12_000), Some(12_000), Some(400 << 20));
    r.limits(l);
    Ok(r.decode()?)
}

/// O quadrado do meio, no tamanho pedido ou menor.
fn quadrada(i: &image::DynamicImage, lado: u32) -> image::RgbaImage {
    let menor = i.width().min(i.height());
    let i = i.crop_imm((i.width() - menor) / 2, (i.height() - menor) / 2, menor, menor);
    let lado = lado.min(menor).max(1);
    i.resize_exact(lado, lado, image::imageops::FilterType::Triangle).into_rgba8()
}

fn para_a_janela(b: &[u8]) -> Result<Arc<RenderImage>> {
    let mut i = quadrada(&abrir_imagem(b)?, LADO);
    // O GPUI desenha em BGRA.
    i.pixels_mut().for_each(|p| p.0.swap(0, 2));
    Ok(Arc::new(RenderImage::new(vec![image::Frame::new(i)])))
}

fn em_base64(b: &[u8]) -> String {
    const L: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for t in b.chunks(3) {
        let n = t.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - t.len()));
        for i in 0..4 {
            s.push(if i > t.len() { '=' } else { L[(n >> (18 - 6 * i) & 63) as usize] as char });
        }
    }
    s
}

/// A foto do computador como o site a manda: quadrada, até 512 pontos. GIF vai inteiro, para continuar mexendo.
fn preparar(arquivo: &Path) -> Result<(String, Arc<RenderImage>)> {
    ensure!(std::fs::metadata(arquivo)?.len() <= FOTO_MAX, "a foto passa de 20 MB");
    let b = std::fs::read(arquivo)?;
    let mostra = para_a_janela(&b).context("não consegui abrir essa imagem")?;
    if image::guess_format(&b).ok() == Some(image::ImageFormat::Gif) {
        ensure!(b.len() <= GIF_MAX, "o GIF passa de 5 MB");
        return Ok((format!("data:image/gif;base64,{}", em_base64(&b)), mostra));
    }
    let mut png = vec![];
    quadrada(&abrir_imagem(&b)?, LADO_ENVIADA).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)?;
    Ok((format!("data:image/png;base64,{}", em_base64(&png)), mostra))
}

/// As regras do Go Live para o nome de usuário.
pub fn usuario_valido(u: &str) -> bool {
    (3..=USUARIO_MAX).contains(&u.len()) && u.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

impl Janela {
    /// A foto de alguém, se já chegou.
    pub fn foto(&self, url: Option<&str>) -> Option<Arc<RenderImage>> {
        self.fotos.get(&endereco_da_foto(url?)?).cloned().flatten()
    }

    pub fn minha_foto(&self) -> Option<Arc<RenderImage>> {
        self.foto(self.perfil.as_ref()?.foto.as_deref())
    }

    /// Baixa as que ainda não foram pedidas. A que falha fica com o bicho até o app abrir de novo.
    pub fn buscar_fotos(&mut self, urls: impl IntoIterator<Item = String>, cx: &mut Context<Self>) {
        for u in urls.into_iter().filter_map(|u| endereco_da_foto(&u)) {
            if self.fotos.contains_key(&u) {
                continue;
            }
            self.fotos.insert(u.clone(), None);
            let (api, de) = (self.api.clone(), u.clone());
            let vai = cx.background_spawn(async move { para_a_janela(&api.baixar(&de)?) });
            cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
                let Ok(i) = vai.await else { return };
                let _ = j.update(cx, |j, cx| {
                    j.fotos.insert(u, Some(i));
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// Nome, foto e plano da conta.
    pub fn chegou_perfil(&mut self, p: Perfil, cx: &mut Context<Self>) {
        self.buscar_fotos(p.foto.clone(), cx);
        if let Some(c) = &self.conta
            && c.nome != p.nome
        {
            let c = Conta { nome: p.nome.clone(), token: c.token.clone() };
            self.guardar_conta(Some(c), cx);
        }
        self.perfil = Some(p);
        cx.notify();
    }

    pub fn tem(&self, recurso: &str) -> bool {
        self.perfil.as_ref().is_some_and(|p| p.recursos.iter().any(|r| r == recurso))
    }

    pub fn editar_perfil(&mut self, cx: &mut Context<Self>) {
        let Some(token) = self.conta.as_ref().map(|c| c.token.clone()) else { return };
        self.dialogo = Some(Dialogo::Perfil(None));
        let api = self.api.clone();
        let vai = cx.background_spawn(async move { anyhow::Ok((api.perfil(&token)?, api.fotos(&token).unwrap_or_default())) });
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            let r = vai.await;
            let _ = j.update(cx, |j, cx| {
                if !matches!(j.dialogo, Some(Dialogo::Perfil(None))) {
                    return;
                }
                match r {
                    Ok((p, fotos)) => {
                        j.campos.apelido.update(cx, |c, cx| c.por(&p.nome, cx));
                        j.campos.usuario.update(cx, |c, cx| c.por(&p.usuario, cx));
                        j.campos.bio.update(cx, |c, cx| c.por(&p.bio.replace(['\r', '\n'], " "), cx));
                        j.buscar_fotos(fotos.livres.iter().chain(&fotos.galeria).cloned().collect::<Vec<_>>(), cx);
                        j.chegou_perfil(p.clone(), cx);
                        j.dialogo = Some(Dialogo::Perfil(Some(Editando { antes: p, fotos, ..Default::default() })));
                    }
                    Err(e) => {
                        j.dialogo = None;
                        j.recado(format!("Não consegui abrir o perfil: {e:#}"), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub fn editando(&mut self) -> Option<&mut Editando> {
        match &mut self.dialogo {
            Some(Dialogo::Perfil(e)) => e.as_mut(),
            _ => None,
        }
    }

    pub fn escolher_foto(&mut self, foto: Option<String>, cx: &mut Context<Self>) {
        if let Some(e) = self.editando() {
            (e.foto, e.minha) = (Some(foto), None);
        }
        cx.notify();
    }

    pub fn foto_do_computador(&mut self, cx: &mut Context<Self>) {
        let escolha = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Usar esta foto".into()),
        });
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            let Ok(Ok(Some(f))) = escolha.await else { return };
            let Some(f) = f.into_iter().next() else { return };
            let r = cx.background_spawn(async move { preparar(&f) }).await;
            let _ = j.update(cx, |j, cx| {
                if let Some(e) = j.editando() {
                    match r {
                        Ok((dados, mostra)) => (e.foto, e.minha, e.erro) = (Some(Some(dados)), Some(mostra), None),
                        Err(x) => e.erro = Some(format!("{x:#}")),
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn salvar_perfil(&mut self, cx: &mut Context<Self>) {
        let ler = |c: &gpui::Entity<crate::campo::Campo>| c.read(cx).texto();
        let (nome, usuario, bio) = (ler(&self.campos.apelido), ler(&self.campos.usuario), ler(&self.campos.bio));
        let Some(conta) = self.conta.clone() else { return };
        let Some(e) = self.editando().filter(|e| !e.salvando) else { return };
        let outro_usuario = (usuario != e.antes.usuario).then_some(usuario);
        if outro_usuario.as_deref().is_some_and(|u| !usuario_valido(u)) {
            e.erro = Some("O usuário tem de 3 a 20 letras sem acento, números ou _.".into());
            return cx.notify();
        }
        if nome.is_empty() {
            e.erro = Some("O nome não pode ficar vazio.".into());
            return cx.notify();
        }
        let m = Mudanca {
            nome: (nome != e.antes.nome).then_some(nome),
            // A biografia com linhas aparece aqui em uma só; sem mudança, as linhas ficam.
            bio: (bio != e.antes.bio.replace(['\r', '\n'], " ").trim()).then_some(bio),
            foto: e.foto.clone().filter(|f| *f != e.antes.foto),
        };
        if m == Mudanca::default() && outro_usuario.is_none() {
            self.dialogo = None;
            return cx.notify();
        }
        (e.salvando, e.erro) = (true, None);
        let api = self.api.clone();
        let velho = conta.token.clone();
        // O usuário vem antes: a troca dele cria outra sessão, que precisa ser guardada mesmo se o resto falhar.
        let vai = cx.background_spawn(async move {
            let token = match outro_usuario.map(|u| api.mudar_usuario(&conta.token, &u)) {
                Some(Err(e)) => return (None, Err(e)),
                Some(Ok(t)) => Some(t),
                None => None,
            };
            let usa = token.as_ref().unwrap_or(&conta.token);
            let p = if m == Mudanca::default() { Ok(()) } else { api.mudar_perfil(usa, &m).map(drop) };
            let p = p.and_then(|()| api.perfil(usa));
            (token, p)
        });
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            let (token, r) = vai.await;
            let _ = j.update(cx, |j, cx| {
                // Saiu da conta enquanto salvava.
                if j.conta.as_ref().is_none_or(|c| c.token != velho) {
                    return;
                }
                if let Some(token) = token {
                    let nome = j.conta.as_ref().map(|c| c.nome.clone()).unwrap_or_default();
                    j.guardar_conta(Some(Conta { nome, token }), cx);
                }
                match r {
                    Ok(p) => {
                        j.chegou_perfil(p, cx);
                        if matches!(j.dialogo, Some(Dialogo::Perfil(_))) {
                            j.dialogo = None;
                        }
                        // A sala em que a pessoa está também vê o nome e a foto novos.
                        if j.ch.is_some() {
                            j.pedir(Pedido::Registrar { nome: j.nome(), conta: j.conta.as_ref().map(|c| c.token.clone()) });
                        }
                        j.recado("Perfil salvo.", cx);
                    }
                    Err(x) => match j.editando() {
                        Some(e) => (e.salvando, e.erro) = (false, Some(format!("{x:#}"))),
                        None => j.recado(format!("O perfil não foi salvo: {x:#}"), cx),
                    },
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn base64_como_o_padrao() {
        for (a, b) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(em_base64(a.as_bytes()), b);
        }
        assert_eq!(em_base64(&[0xfb, 0xff, 0xfe]), "+//+");
    }

    #[test]
    fn a_foto_vai_quadrada_e_pequena() {
        let f = std::env::temp_dir().join(format!("golive-foto-{}.png", std::process::id()));
        image::RgbaImage::from_fn(1600, 900, |x, _| image::Rgba([(x / 8) as u8, 40, 90, 255])).save(&f).unwrap();
        let (dados, mostra) = preparar(&f).unwrap();
        std::fs::remove_file(&f).unwrap();
        assert!(dados.starts_with("data:image/png;base64,"));
        assert_eq!(mostra.size(0).width.0, LADO as i32);
        std::fs::write(&f, b"isto nao e imagem").unwrap();
        assert!(preparar(&f).is_err());
        std::fs::remove_file(&f).unwrap();
    }

    #[test]
    fn regras_do_usuario() {
        assert!(usuario_valido("ana_01"));
        assert!(!usuario_valido("an") && !usuario_valido("joão") && !usuario_valido("com espaço") && !usuario_valido(&"a".repeat(21)));
    }
}
