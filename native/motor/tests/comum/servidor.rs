//! Servidor de mentira, com o contrato do Go Live que a prova usa. Só para testes locais.
#![allow(dead_code)]

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::mpsc,
};
use tokio_tungstenite::{
    accept_async,
    tungstenite::{Message, protocol::CloseFrame},
};

/// Como o servidor deve se comportar.
#[derive(Default)]
pub struct Modo {
    pub calar_register: bool,
    /// `register-error` com este `retryable`.
    pub recusar_register: Option<bool>,
    /// `join-error` com este motivo.
    pub recusar_join: Option<String>,
    /// Quantas entradas ainda respondem `captcha-required`.
    pub pedir_captcha: u32,
    /// Manda `captchaPass` no `room-state`.
    pub dar_passe: bool,
    /// Recusa abrir o WebSocket: código HTTP e segundos de `retry-after`.
    pub recusar_conexao: Option<(u16, u32)>,
    /// Entrega a resposta de mídia 300 ms depois dos candidatos.
    pub atrasar_resposta: bool,
    pub engolir_resposta: bool,
    /// Entrega a oferta 300 ms depois dos candidatos.
    pub atrasar_oferta: bool,
    /// Serve o que está aqui em `/arquivo/` e guarda ali o que a página mandar.
    pub pasta: Option<PathBuf>,
    /// O que as rotas de consulta respondem: caminho e corpo.
    pub rotas: BTreeMap<String, Value>,
    /// Quem tem conta: nome e endereço da foto.
    pub contas: BTreeMap<String, String>,
}

struct Cliente {
    nome: String,
    sala: Option<String>,
    saida: mpsc::UnboundedSender<Message>,
    estado: Value,
}

#[derive(Default)]
struct Dentro {
    modo: Modo,
    clientes: BTreeMap<String, Cliente>,
    recebidas: Vec<(String, Value)>,
    conversas: BTreeMap<String, Vec<Value>>,
    conexoes: usize,
    recusadas: usize,
}

#[derive(Clone)]
pub struct Servidor {
    pub porta: u16,
    dentro: Arc<Mutex<Dentro>>,
}

impl Servidor {
    pub async fn abrir(endereco: &str, porta: u16) -> std::io::Result<Self> {
        let escuta = TcpListener::bind((endereco, porta)).await?;
        let s = Self {
            porta: escuta.local_addr()?.port(),
            dentro: Default::default(),
        };
        let eu = s.clone();
        tokio::spawn(async move {
            while let Ok((tcp, _)) = escuta.accept().await {
                let eu = eu.clone();
                tokio::spawn(async move { eu.atender(tcp).await });
            }
        });
        Ok(s)
    }

    pub fn url(&self) -> String {
        format!("ws://127.0.0.1:{}/ws", self.porta)
    }

    fn tranca(&self) -> MutexGuard<'_, Dentro> {
        self.dentro.lock().unwrap()
    }

    pub fn modo(&self, f: impl FnOnce(&mut Modo)) {
        f(&mut self.tranca().modo)
    }

    /// Quantas conexões WebSocket já foram abertas.
    pub fn conexoes(&self) -> usize {
        self.tranca().conexoes
    }

    pub fn recusadas(&self) -> usize {
        self.tranca().recusadas
    }

    /// Mensagens recebidas deste tipo, na ordem.
    pub fn recebidas(&self, tipo: &str) -> Vec<Value> {
        self.tranca()
            .recebidas
            .iter()
            .filter(|(_, v)| v["type"] == tipo)
            .map(|(_, v)| v.clone())
            .collect()
    }

    pub fn ultima(&self) -> Option<Value> {
        self.tranca().recebidas.last().map(|(_, v)| v.clone())
    }

    /// Manda algo a todo mundo com este nome.
    pub fn mandar(&self, nome: &str, v: Value) {
        for c in self.tranca().clientes.values().filter(|c| c.nome == nome) {
            let _ = c.saida.send(Message::text(v.to_string()));
        }
    }

    pub fn fechar(&self, nome: &str, codigo: u16) {
        for c in self.tranca().clientes.values().filter(|c| c.nome == nome) {
            let _ = c.saida.send(Message::Close(Some(CloseFrame {
                code: codigo.into(),
                reason: "".into(),
            })));
        }
    }

    /// Corta sem despedida, como uma queda de rede.
    pub fn derrubar(&self, nome: &str) {
        self.tranca().clientes.retain(|_, c| c.nome != nome);
    }

    async fn atender(self, mut tcp: TcpStream) {
        let mut inicio = [0u8; 512];
        let Ok(n) = tcp.peek(&mut inicio).await else {
            return;
        };
        let linha = String::from_utf8_lossy(&inicio[..n])
            .lines()
            .next()
            .unwrap_or_default()
            .to_owned();
        let caminho = linha.split(' ').nth(1).unwrap_or("/").to_owned();
        if !caminho.starts_with("/ws") {
            let _ = self.http(&mut tcp, &caminho).await;
            return;
        }
        let recusa = self.tranca().modo.recusar_conexao;
        if let Some((codigo, segundos)) = recusa {
            self.tranca().recusadas += 1;
            let _ = tcp.read(&mut [0u8; 4096]).await;
            let r = format!(
                "HTTP/1.1 {codigo} Nao\r\nretry-after: {segundos}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
            );
            let _ = tcp.write_all(r.as_bytes()).await;
            return;
        }
        let Ok(ws) = accept_async(tcp).await else {
            return;
        };
        let (mut escreve, mut le) = ws.split();
        let (saida, mut fila) = mpsc::unbounded_channel::<Message>();
        let provisorio = {
            let mut d = self.tranca();
            d.conexoes += 1;
            format!("c{}", d.conexoes)
        };
        let _ = saida.send(Message::text(
            json!({"type":"welcome","id":provisorio}).to_string(),
        ));
        let mut id = provisorio;
        // Guardado aqui só até o `register`: depois quem segura é `clientes`, e tirar de lá corta a conexão.
        let mut minha = Some(saida);
        loop {
            tokio::select! {
                m = fila.recv() => match m {
                    Some(m) => {
                        let fim = m.is_close();
                        if escreve.send(m).await.is_err() || fim { break }
                    }
                    None => break,
                },
                m = le.next() => match m {
                    Some(Ok(Message::Text(t))) => {
                        let Ok(v) = serde_json::from_str::<Value>(&t) else { continue };
                        self.receber(&mut id, &mut minha, v);
                    }
                    Some(Ok(_)) => {}
                    _ => break,
                },
            }
        }
        self.saiu(&id, true);
    }

    fn receber(
        &self,
        id: &mut String,
        minha: &mut Option<mpsc::UnboundedSender<Message>>,
        v: Value,
    ) {
        let mut d = self.tranca();
        d.recebidas.push((id.clone(), v.clone()));
        match v["type"].as_str().unwrap_or_default() {
            "register" => {
                if d.modo.calar_register {
                    return;
                }
                let saida = match (minha.as_ref(), d.clientes.get(id.as_str())) {
                    (Some(s), _) => s.clone(),
                    (None, Some(c)) => c.saida.clone(),
                    _ => return,
                };
                let diga = |v: Value| {
                    let _ = saida.send(Message::text(v.to_string()));
                };
                if let Some(retryable) = d.modo.recusar_register {
                    return diga(
                        json!({"type":"register-error","message":"não","retryable":retryable}),
                    );
                }
                // Como o site: quem volta com o próprio id fica com ele.
                if let Some(antigo) = v["clientId"].as_str() {
                    *id = antigo.to_owned();
                }
                let nome = v["name"].as_str().unwrap_or("?").to_owned();
                let mut r = json!({"type":"registered","id":id,"name":nome,"account":null});
                if v["token"].is_null() {
                    r["guestToken"] = json!(format!("convidado-{id}"));
                }
                diga(r);
                if let Some(c) = d.clientes.get_mut(id.as_str()).filter(|c| c.nome != nome) {
                    c.nome.clone_from(&nome);
                    if let Some(sala) = c.sala.clone() {
                        avisar(&d, &sala, id, json!({"type":"peer-renamed","id":id,"name":nome,"avatarUrl":"/nova.png"}));
                    }
                }
                if let Some(saida) = minha.take() {
                    let mut estado = v["role"].as_str().map_or(json!({}), |r| json!({"role":r}));
                    if let Some(foto) = d.modo.contas.get(&nome) {
                        estado["avatarUrl"] = json!(foto);
                        estado["userId"] = json!(format!("u-{nome}"));
                    }
                    d.clientes.insert(
                        id.clone(),
                        Cliente {
                            nome,
                            sala: None,
                            saida,
                            estado,
                        },
                    );
                }
            }
            "join" => {
                let sala = v["room"].as_str().unwrap_or_default().to_owned();
                let recusa = if d.modo.pedir_captcha > 0 {
                    d.modo.pedir_captcha -= 1;
                    Some(json!({"type":"captcha-required","message":"não"}))
                } else {
                    d.modo
                        .recusar_join
                        .as_ref()
                        .map(|r| json!({"type":"join-error","reason":r}))
                };
                let peers: Vec<Value> = d
                    .clientes
                    .iter()
                    .filter(|(_, c)| c.sala.as_ref() == Some(&sala))
                    .map(|(i, c)| ficha(i, c))
                    .collect();
                let passe = d.modo.dar_passe;
                let conversa = d.conversas.get(&sala).cloned().unwrap_or_default();
                let Some(eu) = d.clientes.get_mut(id.as_str()) else {
                    return;
                };
                if let Some(r) = recusa {
                    let _ = eu.saida.send(Message::text(r.to_string()));
                    return;
                }
                eu.sala = Some(sala.clone());
                let mut r = json!({"type":"room-state","room":sala,"selfId":id,"peers":peers,"messages":conversa});
                if passe {
                    r["captchaPass"] = json!("passe-1");
                    r["captchaPassTtl"] = json!(60_000);
                }
                let _ = eu.saida.send(Message::text(r.to_string()));
                let mut chegou = ficha(id, eu);
                chegou["type"] = json!("peer-joined");
                avisar(&d, &sala, id, chegou);
            }
            tipo @ ("sharing" | "mic") => {
                let Some(c) = d.clientes.get_mut(id.as_str()) else {
                    return;
                };
                for (k, x) in v
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter(|(k, _)| *k != "type")
                {
                    c.estado[k] = x.clone();
                }
                let Some(sala) = c.sala.clone() else { return };
                let mut m = v.clone();
                m["type"] = json!(format!("peer-{tipo}"));
                m["id"] = json!(id);
                avisar(&d, &sala, id, m);
            }
            "chat" => {
                let Some((nome, Some(sala))) = d
                    .clientes
                    .get(id.as_str())
                    .map(|c| (c.nome.clone(), c.sala.clone()))
                else {
                    return;
                };
                let n = d.conversas.values().map(Vec::len).sum::<usize>() + 1;
                let m = json!({"type":"chat-message","id":format!("m{n}"),"from":id,"name":nome,"kind":"text","text":v["text"],"ts":n});
                d.conversas.entry(sala.clone()).or_default().push(m.clone());
                avisar(&d, &sala, "", m);
            }
            "signal" => {
                let resposta = v["data"]["kind"] == "answer";
                let oferta = v["data"]["kind"] == "offer";
                if resposta && d.modo.engolir_resposta {
                    return;
                }
                if let Some(c) = v["to"].as_str().and_then(|para| d.clientes.get(para)) {
                    let m = Message::text(
                        json!({"type":"signal","from":id,"data":v["data"]}).to_string(),
                    );
                    if (resposta && d.modo.atrasar_resposta) || (oferta && d.modo.atrasar_oferta) {
                        // Referência fraca: não pode manter viva uma conexão que o teste derrubou.
                        let saida = c.saida.downgrade();
                        tokio::spawn(async move {
                            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                            if let Some(s) = saida.upgrade() {
                                let _ = s.send(m);
                            }
                        });
                    } else {
                        let _ = c.saida.send(m);
                    }
                }
            }
            "leave" => {
                drop(d);
                self.saiu(id, false);
            }
            _ => {}
        }
    }

    fn saiu(&self, id: &str, de_vez: bool) {
        let mut d = self.tranca();
        let sala = d.clientes.get_mut(id).and_then(|c| c.sala.take());
        if de_vez {
            d.clientes.remove(id);
        }
        if let Some(sala) = sala {
            avisar(&d, &sala, id, json!({"type":"peer-left","id":id}));
        }
    }

    async fn arquivo(
        tcp: &mut TcpStream,
        mut pedido: Vec<u8>,
        alvo: PathBuf,
    ) -> std::io::Result<()> {
        let mut corpo = vec![];
        if pedido.starts_with(b"POST") {
            let fim = loop {
                if let Some(i) = pedido.windows(4).position(|w| w == b"\r\n\r\n") {
                    break i + 4;
                }
                if tcp.read_buf(&mut pedido).await? == 0 {
                    return Ok(());
                }
            };
            let cabeca = String::from_utf8_lossy(&pedido[..fim]).to_lowercase();
            let tamanho = cabeca
                .lines()
                .find_map(|l| {
                    l.strip_prefix("content-length:")?
                        .trim()
                        .parse::<usize>()
                        .ok()
                })
                .unwrap_or(0);
            while pedido.len() < fim + tamanho {
                if tcp.read_buf(&mut pedido).await? == 0 {
                    return Ok(());
                }
            }
            std::fs::write(alvo, &pedido[fim..])?;
        } else {
            let tipo = match alvo.extension().and_then(|e| e.to_str()) {
                Some("js") => "text/javascript",
                Some("mp4") => "video/mp4",
                _ => "application/octet-stream",
            };
            corpo = std::fs::read(alvo).unwrap_or_default();
            tcp.write_all(format!("HTTP/1.1 200 OK\r\ncontent-type: {tipo}\r\n").as_bytes())
                .await?;
            tcp.write_all(
                format!(
                    "content-length: {}\r\nconnection: close\r\n\r\n",
                    corpo.len()
                )
                .as_bytes(),
            )
            .await?;
            return tcp.write_all(&corpo).await;
        }
        corpo.extend(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
        tcp.write_all(&corpo).await
    }

    async fn http(&self, tcp: &mut TcpStream, caminho: &str) -> std::io::Result<()> {
        let mut pedido = vec![0u8; 4096];
        let n = tcp.read(&mut pedido).await?;
        pedido.truncate(n);
        let pasta = self.tranca().modo.pasta.clone();
        let nome = caminho
            .split('?')
            .next()
            .unwrap_or_default()
            .strip_prefix("/arquivo/");
        if let Some(alvo) = pasta
            .zip(nome.filter(|n| !n.contains("..")))
            .map(|(p, n)| p.join(n))
        {
            return Self::arquivo(tcp, pedido, alvo).await;
        }
        let rota = caminho.split('?').next().unwrap_or_default();
        let pronta = self.tranca().modo.rotas.get(rota).cloned();
        if let Some(v) = pronta {
            let v = v.to_string();
            let r = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{v}",
                v.len()
            );
            return tcp.write_all(r.as_bytes()).await;
        }
        let (tipo, corpo) = match caminho.split('?').next().unwrap_or_default() {
            "/relatorio" => {
                let d = self.tranca();
                let itens: Vec<Value> = d
                    .recebidas
                    .iter()
                    .map(|(de, v)| json!({"de":de,"msg":v}))
                    .collect();
                (
                    "200 OK\r\ncontent-type: application/json",
                    json!(itens).to_string(),
                )
            }
            "/pagina.html" => (
                "200 OK\r\ncontent-type: text/html; charset=utf-8",
                include_str!("../../web/pagina.html").to_owned(),
            ),
            _ => ("404 Not Found", String::new()),
        };
        let r = format!(
            "HTTP/1.1 {tipo}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{corpo}",
            corpo.len()
        );
        tcp.write_all(r.as_bytes()).await
    }
}

fn ficha(id: &str, c: &Cliente) -> Value {
    let mut v = c.estado.clone();
    v["id"] = json!(id);
    v["name"] = json!(c.nome);
    v
}

fn avisar(d: &Dentro, sala: &str, menos: &str, v: Value) {
    for (_, c) in d
        .clientes
        .iter()
        .filter(|(i, c)| *i != menos && c.sala.as_deref() == Some(sala))
    {
        let _ = c.saida.send(Message::text(v.to_string()));
    }
}
