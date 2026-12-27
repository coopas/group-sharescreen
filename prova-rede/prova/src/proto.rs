//! Mensagens trocadas com o servidor e entre as pessoas (lib/signalingClient.ts, lib/useRoomMedia.ts).

use serde_json::{Map, Value, json};

/// Versão que o app declara. Não imita o site nem outro cliente.
pub const VERSAO: &str = "native/0.0.0";

#[derive(Debug, Clone, PartialEq)]
pub enum ParaServidor {
    Register(Registro),
    Join(Entrada),
    Leave,
    Sharing(Ligado),
    Mic { mic: bool },
    Signal { to: String, data: Midia },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Registro {
    pub name: String,
    pub client_id: Option<String>,
    pub token: Option<String>,
    /// Opcionais no site também. A prova não manda: `installId` alimenta a contagem de instalações do dono.
    pub install_id: Option<String>,
    pub device_id: Option<String>,
    pub version: String,
    pub announces_leave: bool,
    pub background: bool,
    pub idle_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entrada {
    pub room: String,
    pub turnstile_token: Option<String>,
    pub captcha_pass: Option<String>,
    pub confirm_device: bool,
    pub streamer_mode: bool,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Default)]
pub struct Ligado {
    pub screen: bool,
    pub camera: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DoServidor {
    Welcome { id: String },
    Registered { id: String, name: String, guest_token: Option<String>, passe: Option<Passe> },
    RoomState { self_id: String, peers: Vec<Pessoa>, passe: Option<Passe> },
    PeerJoined(Pessoa),
    PeerLeft { id: String },
    JoinError { reason: String },
    RegisterError { message: String, retryable: bool },
    CaptchaRequired,
    Signal { from: String, data: Midia },
    PermissionDenied { permission: String },
    GuestLimit,
    AdGate,
    /// Só o nome do tipo: o resto pode ter dados de alguém.
    Outra(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Passe {
    pub valor: String,
    pub ttl_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pessoa {
    pub id: String,
    pub name: String,
    pub role: Option<String>,
    pub screen: bool,
    pub camera: bool,
    pub mic: bool,
}

impl Pessoa {
    /// Moderador do site recebe tudo, mas não é mostrado a ninguém da sala.
    pub fn aparece(&self) -> bool {
        self.role.as_deref() != Some("moderator")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Midia {
    pub channel: String,
    pub role: Papel,
    pub kind: Tipo,
    pub sdp: Option<Sdp>,
    pub candidate: Option<Candidato>,
    pub ice_restart: bool,
    pub tier: Option<String>,
    pub idle: bool,
    pub cloudflare: Option<bool>,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Papel {
    Broadcaster,
    Viewer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tipo {
    Offer,
    Answer,
    Ice,
    Stop,
    Resume,
    ReconnectRequest,
    Quality,
    Route,
    Outro(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sdp {
    pub tipo: String,
    pub sdp: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Candidato {
    pub candidate: String,
    pub sdp_mid: Option<String>,
    pub sdp_m_line_index: u32,
}

const TIPOS: [(Tipo, &str); 8] = [
    (Tipo::Offer, "offer"),
    (Tipo::Answer, "answer"),
    (Tipo::Ice, "ice"),
    (Tipo::Stop, "stop"),
    (Tipo::Resume, "resume"),
    (Tipo::ReconnectRequest, "reconnect-request"),
    (Tipo::Quality, "quality"),
    (Tipo::Route, "route"),
];

impl Midia {
    pub fn nova(channel: &str, role: Papel, kind: Tipo) -> Self {
        Self {
            channel: channel.into(),
            role,
            kind,
            sdp: None,
            candidate: None,
            ice_restart: false,
            tier: None,
            idle: false,
            cloudflare: None,
        }
    }

    fn json(&self) -> Value {
        let mut m = Map::new();
        m.insert("channel".into(), json!(self.channel));
        m.insert("role".into(), json!(if self.role == Papel::Broadcaster { "broadcaster" } else { "viewer" }));
        let kind = match &self.kind {
            Tipo::Outro(o) => o,
            t => TIPOS.iter().find(|(x, _)| x == t).map_or("", |(_, n)| n),
        };
        m.insert("kind".into(), json!(kind));
        if let Some(s) = &self.sdp {
            m.insert("sdp".into(), json!({ "type": s.tipo, "sdp": s.sdp }));
        }
        if let Some(c) = &self.candidate {
            m.insert(
                "candidate".into(),
                json!({ "candidate": c.candidate, "sdpMid": c.sdp_mid, "sdpMLineIndex": c.sdp_m_line_index }),
            );
        }
        if self.ice_restart {
            m.insert("iceRestart".into(), json!(true));
        }
        if let Some(t) = &self.tier {
            m.insert("tier".into(), json!(t));
        }
        if self.idle {
            m.insert("idle".into(), json!(true));
        }
        if let Some(c) = self.cloudflare {
            m.insert("cloudflare".into(), json!(c));
        }
        Value::Object(m)
    }

    fn de(v: &Value) -> Option<Self> {
        let kind = v["kind"].as_str()?;
        let mut m = Midia::nova(
            v["channel"].as_str()?,
            match v["role"].as_str()? {
                "broadcaster" => Papel::Broadcaster,
                "viewer" => Papel::Viewer,
                _ => return None,
            },
            TIPOS.iter().find(|(_, n)| *n == kind).map_or_else(|| Tipo::Outro(kind.into()), |(t, _)| t.clone()),
        );
        m.sdp = texto(&v["sdp"]["sdp"]).zip(texto(&v["sdp"]["type"])).map(|(sdp, tipo)| Sdp { tipo, sdp });
        m.candidate = texto(&v["candidate"]["candidate"]).map(|candidate| Candidato {
            candidate,
            sdp_mid: texto(&v["candidate"]["sdpMid"]),
            sdp_m_line_index: v["candidate"]["sdpMLineIndex"].as_u64().unwrap_or(0) as u32,
        });
        m.ice_restart = v["iceRestart"] == true;
        m.tier = texto(&v["tier"]);
        m.idle = v["idle"] == true;
        m.cloudflare = v["cloudflare"].as_bool();
        Some(m)
    }
}

fn texto(v: &Value) -> Option<String> {
    v.as_str().map(Into::into)
}

fn passe(v: &Value) -> Option<Passe> {
    Some(Passe { valor: texto(&v["captchaPass"])?, ttl_ms: v["captchaPassTtl"].as_u64()? })
}

fn pessoa(v: &Value) -> Option<Pessoa> {
    Some(Pessoa {
        id: texto(&v["id"])?,
        name: texto(&v["name"])?,
        role: texto(&v["role"]),
        screen: v["screen"] == true,
        camera: v["camera"] == true,
        mic: v["mic"] == true,
    })
}

/// `None` para o que não é mensagem ou veio sem os campos que o tipo exige.
pub fn ler(entrada: &str) -> Option<DoServidor> {
    let v: Value = serde_json::from_str(entrada).ok()?;
    Some(match v["type"].as_str()? {
        "welcome" => DoServidor::Welcome { id: texto(&v["id"])? },
        "registered" => DoServidor::Registered {
            id: texto(&v["id"])?,
            name: texto(&v["name"])?,
            guest_token: texto(&v["guestToken"]),
            passe: passe(&v),
        },
        "room-state" => DoServidor::RoomState {
            self_id: texto(&v["selfId"])?,
            peers: v["peers"].as_array()?.iter().filter_map(pessoa).collect(),
            passe: passe(&v),
        },
        "peer-joined" => DoServidor::PeerJoined(pessoa(&v)?),
        "peer-left" => DoServidor::PeerLeft { id: texto(&v["id"])? },
        "join-error" => DoServidor::JoinError { reason: texto(&v["reason"]).unwrap_or_default() },
        "register-error" => DoServidor::RegisterError {
            message: texto(&v["message"]).unwrap_or_default(),
            retryable: v["retryable"] == true,
        },
        "captcha-required" => DoServidor::CaptchaRequired,
        "signal" => DoServidor::Signal { from: texto(&v["from"])?, data: Midia::de(&v["data"])? },
        "room-permission-denied" => {
            DoServidor::PermissionDenied { permission: texto(&v["permission"]).unwrap_or_default() }
        }
        "guest-broadcast-limit" => DoServidor::GuestLimit,
        "broadcast-ad-gate" => DoServidor::AdGate,
        outra => DoServidor::Outra(outra.into()),
    })
}

pub fn escrever(m: &ParaServidor) -> String {
    let v = match m {
        ParaServidor::Register(r) => {
            let mut v = json!({
                "type": "register",
                "name": r.name,
                "version": r.version,
                "announcesLeave": r.announces_leave,
                "background": r.background,
                "idleMs": r.idle_ms,
            });
            if let Some(c) = &r.client_id {
                v["clientId"] = json!(c);
            }
            if let Some(t) = &r.token {
                v["token"] = json!(t);
            }
            if let Some(i) = &r.install_id {
                v["installId"] = json!(i);
            }
            if let Some(d) = &r.device_id {
                v["deviceId"] = json!(d);
            }
            v
        }
        ParaServidor::Join(e) => {
            let mut v = json!({
                "type": "join",
                "room": e.room,
                "turnstileToken": e.turnstile_token,
                "confirmDevice": e.confirm_device,
                "streamerMode": e.streamer_mode,
            });
            if let Some(p) = &e.captcha_pass {
                v["captchaPass"] = json!(p);
            }
            v
        }
        ParaServidor::Leave => json!({ "type": "leave" }),
        ParaServidor::Sharing(l) => json!({
            "type": "sharing",
            "sharing": l.screen || l.camera,
            "screen": l.screen,
            "camera": l.camera,
            "files": [],
            "cameraEffects": false,
            "phoneCamera": false,
            "screens": l.screen as u8,
            "cameras": l.camera as u8,
        }),
        ParaServidor::Mic { mic } => json!({ "type": "mic", "mic": mic }),
        ParaServidor::Signal { to, data } => json!({ "type": "signal", "to": to, "data": data.json() }),
    };
    v.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, from_str, json};

    fn json_de(m: &ParaServidor) -> Value {
        from_str(&escrever(m)).unwrap()
    }

    #[test]
    fn mensagens_no_formato_do_site() {
        let entrada = |token: Option<&str>, passe: Option<&str>| {
            ParaServidor::Join(Entrada {
                room: "priv-a-000001".into(),
                turnstile_token: token.map(Into::into),
                captcha_pass: passe.map(Into::into),
                confirm_device: false,
                streamer_mode: false,
            })
        };
        assert_eq!(
            json_de(&entrada(Some("t"), None)),
            json!({"type":"join","room":"priv-a-000001","turnstileToken":"t","confirmDevice":false,"streamerMode":false})
        );
        assert_eq!(
            json_de(&entrada(None, Some("p"))),
            json!({"type":"join","room":"priv-a-000001","turnstileToken":null,"captchaPass":"p","confirmDevice":false,"streamerMode":false})
        );
        assert_eq!(
            json_de(&ParaServidor::Sharing(Ligado { screen: true, camera: false })),
            json!({"type":"sharing","sharing":true,"screen":true,"camera":false,"files":[],"cameraEffects":false,"phoneCamera":false,"screens":1,"cameras":0})
        );
        assert_eq!(json_de(&ParaServidor::Mic { mic: true }), json!({"type":"mic","mic":true}));
        assert_eq!(json_de(&ParaServidor::Leave), json!({"type":"leave"}));
    }

    #[test]
    fn registro_nao_se_passa_por_outro_cliente() {
        let j = json_de(&ParaServidor::Register(Registro {
            name: "Prova Rust".into(),
            client_id: None,
            token: None,
            install_id: None,
            device_id: None,
            version: VERSAO.into(),
            announces_leave: true,
            background: false,
            idle_ms: 0,
        }));
        assert_eq!(
            j,
            json!({"type":"register","name":"Prova Rust","version":"native/0.0.0","announcesLeave":true,"background":false,"idleMs":0})
        );
    }

    #[test]
    fn midia_vai_so_com_o_que_tem() {
        let m = Midia { sdp: Some(Sdp { tipo: "offer".into(), sdp: "v=0".into() }), ..Midia::nova("screen", Papel::Broadcaster, Tipo::Offer) };
        assert_eq!(
            json_de(&ParaServidor::Signal { to: "p1".into(), data: m }),
            json!({"type":"signal","to":"p1","data":{"channel":"screen","role":"broadcaster","kind":"offer","sdp":{"type":"offer","sdp":"v=0"}}})
        );
        let c = Candidato { candidate: "candidate:1".into(), sdp_mid: Some("0".into()), sdp_m_line_index: 0 };
        let m = Midia { candidate: Some(c), ..Midia::nova("mic", Papel::Viewer, Tipo::Ice) };
        assert_eq!(
            json_de(&ParaServidor::Signal { to: "p1".into(), data: m })["data"],
            json!({"channel":"mic","role":"viewer","kind":"ice","candidate":{"candidate":"candidate:1","sdpMid":"0","sdpMLineIndex":0}})
        );
    }

    #[test]
    fn le_sinal_de_midia() {
        let Some(DoServidor::Signal { from, data }) =
            ler(r#"{"type":"signal","from":"p1","data":{"channel":"screen","role":"viewer","kind":"quality","tier":"576p30","idle":true}}"#)
        else {
            panic!("não é sinal")
        };
        assert_eq!(from, "p1");
        assert_eq!(data, Midia { tier: Some("576p30".into()), idle: true, ..Midia::nova("screen", Papel::Viewer, Tipo::Quality) });

        let Some(DoServidor::Signal { data, .. }) = ler(
            r#"{"type":"signal","from":"p1","data":{"channel":"screen","role":"broadcaster","kind":"offer","iceRestart":true,"sdp":{"type":"offer","sdp":"v=0"}}}"#,
        ) else {
            panic!("não é sinal")
        };
        assert!(data.ice_restart);
        assert_eq!(data.sdp, Some(Sdp { tipo: "offer".into(), sdp: "v=0".into() }));
    }

    #[test]
    fn le_a_entrada_na_sala() {
        let r = ler(r#"{"type":"registered","id":"eu","name":"Prova Rust","guestToken":"g","captchaPass":"p","captchaPassTtl":1800000}"#);
        assert_eq!(
            r,
            Some(DoServidor::Registered {
                id: "eu".into(),
                name: "Prova Rust".into(),
                guest_token: Some("g".into()),
                passe: Some(Passe { valor: "p".into(), ttl_ms: 1_800_000 }),
            })
        );
        let ana = Pessoa { id: "p1".into(), name: "Ana".into(), role: Some("moderator".into()), screen: true, camera: false, mic: true };
        let campos = r#""id":"p1","name":"Ana","role":"moderator","screen":true,"camera":null,"mic":true"#;
        assert_eq!(
            ler(&format!(r#"{{"type":"room-state","room":"x","selfId":"eu","peers":[{{{campos}}}],"messages":[]}}"#)),
            Some(DoServidor::RoomState { self_id: "eu".into(), peers: vec![ana.clone()], passe: None })
        );
        assert_eq!(ler(&format!(r#"{{"type":"peer-joined",{campos}}}"#)), Some(DoServidor::PeerJoined(ana)));
        assert_eq!(
            ler(r#"{"type":"register-error","message":"x","retryable":true}"#),
            Some(DoServidor::RegisterError { message: "x".into(), retryable: true })
        );
    }

    #[test]
    fn moderador_nao_aparece() {
        let p = |role: Option<&str>| Pessoa { id: "a".into(), name: "A".into(), role: role.map(Into::into), screen: false, camera: false, mic: false };
        assert!(p(None).aparece());
        assert!(p(Some("obs")).aparece());
        assert!(!p(Some("moderator")).aparece());
    }

    #[test]
    fn desconhecida_nao_derruba() {
        assert_eq!(ler(r#"{"type":"x-nova"}"#), Some(DoServidor::Outra("x-nova".into())));
        assert_eq!(ler("["), None);
        assert_eq!(ler("{}"), None);
        // Tipo conhecido, sem o que ele exige: ignora, não quebra.
        assert_eq!(ler(r#"{"type":"signal","from":"p1"}"#), None);
        let Some(DoServidor::Signal { data, .. }) =
            ler(r#"{"type":"signal","from":"p1","data":{"channel":"screen","role":"viewer","kind":"diag"}}"#)
        else {
            panic!("não é sinal")
        };
        assert_eq!(data.kind, Tipo::Outro("diag".into()));
    }
}
