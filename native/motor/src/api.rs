//! O que o Go Live responde por HTTP. Bloqueia: chame fora da linha da interface.

use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::time::Duration;
use ureq::Agent;

pub const OFICIAL: &str = "wss://apigolive.nemtudo.me/ws";

#[derive(Clone)]
pub struct Api {
    base: String,
    agente: Agent,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sala {
    pub codigo: String,
    pub descricao: String,
    pub pessoas: u64,
    pub telas: u64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Parceiro {
    pub id: String,
    pub titulo: String,
    pub descricao: String,
    pub imagem: Option<String>,
    pub botao: String,
    pub link: String,
    pub video: Option<String>,
}

/// O que a conta mostra aos outros, e o que o plano dela libera.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Perfil {
    pub usuario: String,
    pub nome: String,
    pub bio: String,
    pub foto: Option<String>,
    pub recursos: Vec<String>,
}

/// As fotos que a conta pode usar, na forma que o servidor guarda.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Fotos {
    pub livres: Vec<String>,
    /// Vazia para quem não tem.
    pub galeria: Vec<String>,
    /// Pode mandar uma foto do computador.
    pub envia: bool,
}

/// Só o que muda. O resto do perfil fica como está.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mudanca {
    pub nome: Option<String>,
    pub bio: Option<String>,
    /// Endereço de uma das `Fotos` ou `data:` com a imagem; `Some(None)` tira a foto.
    pub foto: Option<Option<String>>,
}

pub const SITE: &str = "https://golive.nemtudo.me";

/// O endereço inteiro de uma foto, sem os enfeites que vêm depois do `#`.
pub fn endereco_da_foto(url: &str) -> Option<String> {
    let u = url.split('#').next().filter(|u| !u.is_empty())?;
    if u.starts_with('/') && !u.starts_with("//") {
        return Some(format!("{SITE}{u}"));
    }
    u.starts_with("https://").then(|| u.to_owned())
}

fn perfil_de(v: &Value) -> Option<Perfil> {
    let a = if v["account"].is_object() { &v["account"] } else { v };
    let t = |c: &str| a[c].as_str().unwrap_or_default().to_owned();
    let usuario = t("username");
    let nome = Some(t("displayName")).filter(|n| !n.is_empty()).unwrap_or_else(|| usuario.clone());
    let recursos = a["features"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(Into::into)).collect();
    (!nome.is_empty()).then(|| Perfil { usuario, nome, bio: t("bio"), foto: a["avatarUrl"].as_str().map(Into::into), recursos })
}

/// O número da sessão, que vem escrito no meio do token.
fn sessao_do_token(token: &str) -> Option<String> {
    let meio = token.split('.').nth(1)?.replace('-', "+").replace('_', "/");
    let meio = format!("{meio}{}", "=".repeat(meio.len().wrapping_neg() % 4));
    let v: Value = serde_json::from_slice(&gstreamer::glib::base64_decode(&meio)).ok()?;
    v["sid"].as_str().map(Into::into)
}

impl Api {
    /// A partir do endereço do WebSocket, como o site.
    pub fn nova(ws: &str) -> Self {
        let base = ws.replacen("ws", "http", 1);
        let agente = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .user_agent(concat!("golive-rust/", env!("CARGO_PKG_VERSION")))
            .http_status_as_error(false)
            .build()
            .into();
        Self {
            base: base.trim_end_matches('/').trim_end_matches("/ws").into(),
            agente,
        }
    }

    fn ler(&self, caminho: &str, conta: Option<&str>) -> Result<Value> {
        let mut p = self.agente.get(format!("{}{caminho}", self.base));
        if let Some(t) = conta {
            p = p.header("Authorization", format!("Bearer {t}"));
        }
        let mut r = p.call().context("sem conexão com o Go Live")?;
        if !r.status().is_success() {
            bail!("o Go Live respondeu {}", r.status().as_u16());
        }
        Ok(r.body_mut().read_json()?)
    }

    /// As salas públicas com gente, das mais cheias para as mais vazias.
    pub fn salas(&self) -> Result<Vec<Sala>> {
        let v = self.ler("/rooms", None)?;
        let mut salas: Vec<_> = v["rooms"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| {
                Some(Sala {
                    codigo: s["handle"].as_str()?.into(),
                    descricao: s["description"].as_str().unwrap_or_default().into(),
                    pessoas: s["peopleCount"].as_u64().unwrap_or(0),
                    telas: s["screenCount"].as_u64().unwrap_or(0),
                })
            })
            .collect();
        salas.sort_by(|a, b| {
            b.pessoas
                .cmp(&a.pessoas)
                .then_with(|| a.codigo.cmp(&b.codigo))
        });
        Ok(salas)
    }

    /// Entrar em uma sala que não existe cria outra; um dígito errado não pode fazer isso sem querer.
    pub fn existe(&self, sala: &str) -> Result<bool> {
        Ok(self.ler(&format!("/rooms/{sala}/exists"), None)?["exists"] == true)
    }

    /// Como a conta aparece para os outros.
    pub fn perfil(&self, conta: &str) -> Result<Perfil> {
        perfil_de(&self.ler("/auth/me", Some(conta))?).context("o Go Live não disse o nome da conta")
    }

    pub fn fotos(&self, conta: &str) -> Result<Fotos> {
        let v = self.ler("/account/avatars", Some(conta))?;
        let l = |c: &str| v[c].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(Into::into)).collect();
        let sim = |a: &str, b: &str| v[a] == true || v[b] == true;
        Ok(Fotos {
            livres: l("defaults"),
            galeria: if sim("canUseGallery", "freeGallery") { l("gallery") } else { vec![] },
            envia: sim("canUpload", "freeUpload"),
        })
    }

    fn remendar(&self, caminho: &str, conta: &str, corpo: Value) -> Result<Value> {
        let p = self.agente.patch(format!("{}{caminho}", self.base)).header("Authorization", format!("Bearer {conta}"));
        let mut r = p.send_json(corpo).context("sem conexão com o Go Live")?;
        let v: Value = r.body_mut().read_json().unwrap_or_default();
        if r.status().is_success() {
            return Ok(v);
        }
        match v["error"].as_str().filter(|e| !e.is_empty()) {
            Some(e) => bail!("{e}"),
            None => bail!("o Go Live respondeu {}", r.status().as_u16()),
        }
    }

    pub fn mudar_perfil(&self, conta: &str, m: &Mudanca) -> Result<Perfil> {
        let mut c = serde_json::Map::new();
        if let Some(n) = &m.nome {
            c.insert("displayName".into(), n.as_str().into());
        }
        if let Some(b) = &m.bio {
            c.insert("bio".into(), if b.is_empty() { Value::Null } else { b.as_str().into() });
        }
        if let Some(f) = &m.foto {
            c.insert("avatar".into(), f.as_deref().map_or(Value::Null, Into::into));
        }
        perfil_de(&self.remendar("/account/profile", conta, c.into())?).context("o Go Live não devolveu o perfil")
    }

    /// Troca o nome de usuário. A sessão antiga deixa de valer: guarde a que volta.
    pub fn mudar_usuario(&self, conta: &str, usuario: &str) -> Result<String> {
        let v = self.remendar("/account/username", conta, serde_json::json!({ "username": usuario }))?;
        Ok(v["token"].as_str().context("o Go Live não devolveu a sessão nova")?.into())
    }

    /// Troca a sessão por uma nova. `None` quando o Go Live diz que ela acabou; erro de rede não encerra nada.
    pub fn renovar(&self, conta: &str) -> Result<Option<String>> {
        let p = self.agente.post(format!("{}/auth/session/refresh", self.base));
        let mut r = p.header("Authorization", format!("Bearer {conta}")).send_empty()?;
        let v: Value = r.body_mut().read_json().unwrap_or_default();
        if r.status().as_u16() == 401 && v["sessionEnded"] == true {
            return Ok(None);
        }
        Ok(Some(v["token"].as_str().context("sessão não renovada")?.into()))
    }

    /// Encerra a sessão no Go Live, como o site faz ao sair: uma cópia deste token deixa de valer.
    pub fn encerrar(&self, conta: &str) -> Result<()> {
        let sid = sessao_do_token(conta).context("token sem sessão")?;
        let p = self.agente.post(format!("{}/auth/sessions/revoke", self.base));
        let r = p.header("Authorization", format!("Bearer {conta}")).send_json(serde_json::json!({ "sid": sid }))?;
        anyhow::ensure!(r.status().is_success(), "o Go Live respondeu {}", r.status().as_u16());
        Ok(())
    }

    /// Quem assina pode ter pedido para não ver o cartão dos parceiros.
    pub fn quer_parceiros(&self, conta: &str) -> Result<bool> {
        let v = self.ler("/auth/me", Some(conta))?;
        let a = if v["account"].is_object() { &v["account"] } else { &v };
        let pro = a["features"].as_array().is_some_and(|f| f.iter().any(|x| x == "no_ads"));
        Ok(!(pro && matches!(a["partnerAdsMode"].as_str(), Some("never" | "rewards"))))
    }

    /// Os servidores de passagem que o plano da conta inclui, no formato do GStreamer.
    pub fn turn(&self, conta: Option<&str>) -> Result<Vec<String>> {
        let v = self.ler("/ice-servers", conta)?;
        if v["locked"] == true {
            return Ok(vec![]);
        }
        let cloudflare = if v["disabled"] == true {
            None
        } else {
            v["iceServers"].as_array()
        };
        let proprios = v["own"]["iceServers"].as_array();
        Ok(cloudflare
            .into_iter()
            .chain(proprios)
            .flatten()
            .flat_map(turn_de)
            .collect())
    }

    pub fn parceiro(&self, atual: Option<&str>) -> Result<Option<Parceiro>> {
        let pedido = atual
            .map(|a| format!("?current={}", fechar(a)))
            .unwrap_or_default();
        Ok(parceiro_de(
            &self.ler(&format!("/partner{pedido}"), None)?["partner"],
        ))
    }

    pub fn anuncio_da_pausa(&self) -> Result<Option<Parceiro>> {
        Ok(parceiro_de(&self.ler("/partner/ad-gate", None)?["partner"])
            .filter(|p| p.video.is_some()))
    }

    /// A imagem de um parceiro ou a foto de alguém, até 8 MB.
    pub fn baixar(&self, url: &str) -> Result<Vec<u8>> {
        // Contra um servidor local, nada vem do site de verdade.
        let local = url.strip_prefix(SITE).filter(|_| self.base.starts_with("http://"));
        let url = &local.map_or_else(|| url.to_owned(), |r| format!("{}{r}", self.base));
        let mut r = self.agente.get(url).call()?;
        if !r.status().is_success() {
            bail!("imagem: {}", r.status().as_u16());
        }
        Ok(r.body_mut().with_config().limit(8 << 20).read_to_vec()?)
    }
}

fn parceiro_de(v: &Value) -> Option<Parceiro> {
    let t = |c: &str| v[c].as_str().unwrap_or_default().to_owned();
    let web = |c: &str| {
        v[c].as_str()
            .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
            .map(Into::into)
    };
    Some(Parceiro {
        id: v["id"].as_str()?.into(),
        titulo: t("title"),
        descricao: t("description"),
        imagem: web("imageUrl"),
        botao: t("buttonLabel"),
        link: web("buttonUrl").unwrap_or_default(),
        video: web("rewardVideoUrl"),
    })
}

fn turn_de(s: &Value) -> Vec<String> {
    let (Some(u), Some(c)) = (s["username"].as_str(), s["credential"].as_str()) else {
        return vec![];
    };
    let urls = s["urls"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str);
    urls.filter_map(|url| {
        let (esquema, resto) = url
            .split_once(':')
            .filter(|(e, _)| matches!(*e, "turn" | "turns"))?;
        Some(format!("{esquema}://{}:{}@{resto}", fechar(u), fechar(c)))
    })
    .collect()
}

fn fechar(s: &str) -> String {
    let livre = |b: u8| b.is_ascii_alphanumeric() || b"-_.~".contains(&b);
    s.bytes()
        .map(|b| {
            if livre(b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_sessao_vem_no_token() {
        // {"sid":"a-b?>1","u":"ã"}, com os sinais que o base64 da internet troca.
        assert_eq!(sessao_do_token("x.eyJzaWQiOiJhLWI_PjEiLCJ1Ijoiw6MifQ.y").as_deref(), Some("a-b?>1"));
        for ruim in ["", "x", "x.@@.y", "x.e30.y"] {
            assert_eq!(sessao_do_token(ruim), None);
        }
    }

    #[test]
    fn turn_no_formato_do_gstreamer() {
        let s = json!({"urls":["turn:t.x.com:3478?transport=udp","stun:t.x.com"],"username":"1:a","credential":"p/+="});
        assert_eq!(
            turn_de(&s),
            ["turn://1%3Aa:p%2F%2B%3D@t.x.com:3478?transport=udp"]
        );
        assert!(turn_de(&json!({"urls":["turn:t.x.com"]})).is_empty());
    }

    #[test]
    fn endereco_do_http_vem_do_websocket() {
        assert_eq!(Api::nova(OFICIAL).base, "https://apigolive.nemtudo.me");
        assert_eq!(
            Api::nova("ws://127.0.0.1:90/ws").base,
            "http://127.0.0.1:90"
        );
    }

    #[test]
    fn parceiro_so_com_link_da_web() {
        let p = parceiro_de(&json!({"id":"a","title":"T","buttonUrl":"file:///etc/passwd","rewardVideoUrl":"https://x/v.mp4"})).unwrap();
        assert_eq!(
            (p.link.as_str(), p.video.as_deref()),
            ("", Some("https://x/v.mp4"))
        );
        assert_eq!(parceiro_de(&Value::Null), None);
    }

    #[test]
    fn o_perfil_manda_so_o_que_mudou() {
        let (viu, pedidos) = std::sync::mpsc::channel();
        let eu = crate::de_mentira::servidor(move |_, p| {
            viu.send(p.to_owned()).unwrap();
            if p.starts_with("PATCH /account/username") {
                return if p.contains("\"ocupado\"") {
                    (409, r#"{"error":"Esse nome já existe"}"#.into())
                } else {
                    (200, br#"{"account":{},"token":"novo"}"#.to_vec())
                };
            }
            (200, br##"{"account":{"username":"ana","displayName":"","bio":null,"avatarUrl":"/a.png#shape=square","features":["fps_120"]}}"##.to_vec())
        });
        let api = Api::nova(&eu.replacen("http", "ws", 1));
        let p = api.mudar_perfil("t1", &Mudanca { bio: Some("".into()), foto: Some(None), ..Default::default() }).unwrap();
        assert_eq!((p.nome.as_str(), p.usuario.as_str(), p.recursos.len()), ("ana", "ana", 1), "sem nome, aparece o usuário");
        let pedido = pedidos.recv().unwrap();
        assert!(pedido.to_lowercase().contains("authorization: bearer t1"));
        let corpo: Value = serde_json::from_str(pedido.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert_eq!(corpo, json!({"bio": null, "avatar": null}), "o nome não foi tocado");
        assert_eq!(api.mudar_usuario("t1", "bia").unwrap(), "novo");
        assert_eq!(api.mudar_usuario("t1", "ocupado").unwrap_err().to_string(), "Esse nome já existe");
    }

    #[test]
    fn foto_so_da_web_e_sem_enfeite() {
        let e = |u| endereco_da_foto(u);
        assert_eq!(e("/assets/default_avatars/01.png#deco=x").as_deref(), Some("https://golive.nemtudo.me/assets/default_avatars/01.png"));
        assert_eq!(e("https://cdn.x/a.webp#shape=square").as_deref(), Some("https://cdn.x/a.webp"));
        assert_eq!((e("//mau.com/a"), e("file:///etc/passwd"), e("http://x/a"), e("#none=1")), (None, None, None, None));
    }
}
