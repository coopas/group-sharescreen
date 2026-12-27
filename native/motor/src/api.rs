//! O que o Go Live responde por HTTP. Bloqueia: chame fora da linha da interface.

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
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

#[derive(Debug, Clone, PartialEq)]
pub struct Conta {
    pub token: String,
    pub nome: String,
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

    /// `captcha` vem da página oficial, com a ação `login`.
    pub fn entrar(&self, usuario: &str, senha: &str, captcha: &str) -> Result<Conta> {
        let corpo = json!({ "username": usuario, "password": senha, "turnstileToken": captcha });
        let mut r = self
            .agente
            .post(format!("{}/auth/login", self.base))
            .send_json(corpo)
            .context("sem conexão com o Go Live")?;
        let ok = r.status().is_success();
        let v: Value = r.body_mut().read_json().unwrap_or_default();
        let token = v["token"].as_str().filter(|_| ok);
        let Some(token) = token else {
            bail!(
                "{}",
                v["error"].as_str().unwrap_or("usuário ou senha incorretos")
            )
        };
        let a = &v["account"];
        let nome = a["displayName"]
            .as_str()
            .or(a["username"].as_str())
            .unwrap_or(usuario);
        Ok(Conta {
            token: token.into(),
            nome: nome.into(),
        })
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

    /// A imagem de um parceiro, até 8 MB.
    pub fn baixar(&self, url: &str) -> Result<Vec<u8>> {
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
}
