# Fase 0, prova de rede: plano de implementação

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** descobrir, com medição, se um app em Rust consegue entrar em uma sala real do Go Live e trocar tela e voz com navegadores gastando pouco.

**Architecture:** programa descartável de linha de comando, sem interface. Cada nível de qualidade é codificado uma vez; um distribuidor em Rust entrega os quadros prontos a um `webrtcbin` por pessoa. Quase tudo é provado contra um servidor de mentira e uma página de teste locais; o servidor oficial só entra em passos manuais, em sala privada do autor.

**Tech Stack:** Rust 1.101 (edition 2024), GStreamer 1.28 (`gstreamer`, `gstreamer-app`, `gstreamer-webrtc`, `gstreamer-sdp` 0.25), `ashpd` 0.14, `tokio`, `tokio-tungstenite` 0.30, `serde_json`, `wry` 0.58 + `tao` 0.38 (só o captcha), Chrome 159, Firefox 162, coturn 4.19.

**Spec:** `docs/superpowers/specs/2026-12-26-app-nativo-design.md` (seções "Contrato mínimo", "Mídia" e "Fase 0").

## Global Constraints

- **Som:** nenhum teste toca som no computador. Chrome sempre com `--mute-audio`; áudio recebido vai para `fakesink`. A única exceção é a Tarefa 9, feita junto com a pessoa e com aviso.
- **Captura de tela real:** só em passo marcado **(com a pessoa)**, pelo seletor do sistema. Nos demais, `videotestsrc`.
- **Servidor oficial:** só em passo marcado **(oficial, manual)**, só em sala `priv-prova-rede-NNNNNN` criada pelo autor. Nenhum `cargo test` abre conexão fora de `127.0.0.1` ou do IP da rede local.
- **Captcha:** só a página oficial `https://golive.nemtudo.me/desktop/captcha`, com o User-Agent padrão do WebKitGTK. Nunca resolver, contornar, reaproveitar token nem repetir sozinho.
- **Identidade:** `version: "native/0.0.0"`. Omitir `device` e `fingerprint`. Não imitar `Origin`, navegador nem outro cliente. Se o servidor recusar por isso, parar e falar com o dono.
- **Pausa de anúncio:** ao receber `broadcast-ad-gate`, a prova encerra o vídeo e avisa no terminal.
- **Paradas do servidor:** `room-permission-denied` e `guest-broadcast-limit` encerram o que estava ligado.
- **Registros:** nunca imprimir token, `captchaPass`, código de sala ou endereço IP de outra pessoa.
- **Lugar:** tudo em `prova-rede/`. Não tocar no código do site nem na marca d'água. `spike-rust/` só é apagado na Tarefa 10.
- **Commits:** locais, no branch `spike/rust-gpui`, sem push, terminando com `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`.
- **Instalar pacote** pede `sudo`: a pessoa roda, nunca o agente.

## Critérios de parada

| Quando | O que fazer |
|---|---|
| Captcha não entrega token no WebKitGTK (Tarefa 1) | Parar tudo. Relatório e mensagem ao dono. |
| Servidor recusa o cliente (Tarefa 3) | Parar tudo. Relatório e mensagem ao dono. |
| Tarefa 4, 5, 6, 7 ou 8 falha no `webrtcbin` depois de investigada com `superpowers:systematic-debugging` | Parar e propor plano curto para o caminho B (`str0m`). |
| 6 pessoas custam mais de 50% de um núcleo ou 300 MB (Tarefa 10) | Parar e conversar. |

## Review Focus

1. **Quem assiste sai e volta, ou recarrega a página:** o vídeo volta em até 3 s e a conexão antiga é fechada (Tarefa 5).
2. **Tela parada, com alguém entrando depois:** a imagem aparece em até 2 s (Tarefa 5).
3. **Token de convidado chega durante a entrada:** um só `join` é enviado (Tarefa 3).
4. **Candidato chega antes da descrição do outro lado:** é guardado e usado (Tarefa 4).
5. **Uma pessoa com internet ruim:** as outras não perdem qualidade (Tarefa 6).

## Revisão

Revisado em 2026-12-26 por um leitor independente, que testou os elementos do GStreamer nesta máquina. As 14 correções foram conferidas ou aceitas e já estão no texto. O comportamento com navegadores de verdade ainda não foi testado: é o que a Fase 0 responde.

## Arquivos

```
prova-rede/
  Cargo.toml              workspace: captcha, prova
  captcha/src/main.rs     janela com a página oficial; imprime o token e sai
  captcha/src/mensagem.rs leitura das mensagens da página
  prova/src/proto.rs      mensagens do servidor e de mídia
  prova/src/sessao.rs     WebSocket, register, join, reconexão
  prova/src/niveis.rs     tabela de níveis e escolha por pessoa
  prova/src/hub.rs        distribui quadros prontos, troca em quadro-chave
  prova/src/encoder.rs    fontes, codificadores de vídeo e áudio
  prova/src/captura.rs    seletor de tela do sistema
  prova/src/adaptacao.rs  decide o nível e os bits de cada pessoa
  prova/src/emissor.rs    uma conexão de envio por pessoa e canal
  prova/src/receptor.rs   uma conexão de recepção por pessoa e canal
  prova/src/medidor.rs    CPU, memória, quadros
  prova/src/main.rs       comandos: entrar, transmitir, assistir, medir
  prova/src/bin/servidor-falso.rs
  prova/tests/comum/mod.rs    abre servidor falso, Chrome mudo e lê relatórios
  prova/web/pagina.html       navegador de teste, com o contrato do site
  RELATORIO.md            respostas medidas e decisão
```

---

### Task 1: Captcha oficial em WebKitGTK

**Files:** Create `prova-rede/Cargo.toml`, `prova-rede/.gitignore` (`target/`), `prova-rede/captcha/{Cargo.toml,src/main.rs,src/mensagem.rs}`

**Interfaces:**
- Produces: binário `golive-captcha --action <join_room|login> --lang pt --theme <light|dark>`. Saída 0 e uma linha JSON `{"token":"…"}` no stdout; saída 2 erro da página, 3 expirou, 4 sem chave no site, 5 janela fechada. O motivo vai no stderr, sem o token.
- Produces: `pub enum Msg { Token(String), Interativo, InterativoFim, Erro(String), Expirou, SemChave }` e `pub fn ler(texto: &str) -> Option<Msg>`.

- [ ] **Step 1: Teste que falha** em `mensagem.rs`

```rust
#[test] fn le_as_mensagens_da_pagina() {
    assert_eq!(ler(r#"{"kind":"token","token":"abc","source":"golive-captcha"}"#), Some(Msg::Token("abc".into())));
    assert_eq!(ler(r#"{"kind":"timeout","source":"golive-captcha"}"#), Some(Msg::Expirou));
    assert_eq!(ler(r#"{"kind":"expired","source":"golive-captcha"}"#), Some(Msg::Expirou));
    assert_eq!(ler(r#"{"kind":"error","code":"300010","source":"golive-captcha"}"#), Some(Msg::Erro("300010".into())));
    assert_eq!(ler(r#"{"kind":"unconfigured","source":"golive-captcha"}"#), Some(Msg::SemChave));
}
#[test] fn ignora_o_que_nao_e_da_pagina() {
    assert_eq!(ler(r#"{"kind":"token","token":"abc"}"#), None);
    assert_eq!(ler(r#"{"kind":"token","token":"","source":"golive-captcha"}"#), None);
    assert_eq!(ler("lixo"), None);
}
```

- [ ] **Step 2:** `cd prova-rede && cargo test -p golive-captcha`. Esperado: não compila, `ler` não existe.
- [ ] **Step 3:** implementar `ler` com `serde_json`. Repetir o comando. Esperado: 2 testes passam.
- [ ] **Step 4:** implementar `main.rs`: janela `tao` de 420×220 já visível (página escondida pode travar o desafio), `wry` com perfil temporário. O script de inicialização, só no quadro principal, é exatamente:

```js
window.chrome = window.chrome || {};
window.chrome.webview = { postMessage: (m) => window.ipc.postMessage(m) };
```

  Navegação permitida só para `golive.nemtudo.me`, `challenges.cloudflare.com`, `about:` e `blob:` (o `wry` consulta o filtro também para os quadros internos do desafio). Tudo que for barrado sai no stderr, só com esquema e endereço do site. Limite total de 120 s, com saída 3.
- [ ] **Step 5 (oficial, manual):** rodar 5 vezes `cargo run -p golive-captcha -- --action join_room --lang pt --theme light | wc -c`. Esperado: número maior que 200 em pelo menos 4 das 5, em até 30 s cada, clicando se a página pedir. Se falhar, repetir uma vez à mão com `--sem-filtro` antes de concluir. **Critério de parada.** Anotar o resultado em `RELATORIO.md`.
- [ ] **Step 6:** commit `prova: captcha oficial em janela WebKitGTK`.

---

### Task 2: Mensagens e níveis

**Files:** Create `prova-rede/prova/Cargo.toml`, `prova/src/{lib.rs,proto.rs,niveis.rs}`

**Interfaces (Produces):**

```rust
// proto.rs
pub enum ParaServidor { Register(Registro), Join(Entrada), Leave, Sharing(Ligado), Mic { mic: bool }, Signal { to: String, data: Midia } }
pub struct Registro { pub name: String, pub client_id: Option<String>, pub token: Option<String>, pub install_id: String, pub device_id: String, pub version: String, pub announces_leave: bool, pub background: bool, pub idle_ms: u64 }
pub struct Entrada { pub room: String, pub turnstile_token: Option<String>, pub captcha_pass: Option<String>, pub confirm_device: bool, pub streamer_mode: bool }
pub struct Ligado { pub screen: bool, pub camera: bool }              // serializa todos os campos de setSharing
pub enum DoServidor { Welcome { id: String }, Registered { id: String, name: String, guest_token: Option<String>, passe: Option<Passe> }, RoomState { self_id: String, peers: Vec<Pessoa>, passe: Option<Passe> }, PeerJoined(Pessoa), PeerLeft { id: String }, JoinError { reason: String }, RegisterError { message: String, retryable: bool }, CaptchaRequired, Signal { from: String, data: Midia }, PermissionDenied { permission: String }, GuestLimit, AdGate, Outra(String) }
pub struct Passe { pub valor: String, pub ttl_ms: u64 }
pub struct Pessoa { pub id: String, pub name: String, pub role: Option<String>, pub screen: bool, pub camera: bool, pub mic: bool }
pub struct Midia { pub channel: String, pub role: Papel, pub kind: Tipo, pub sdp: Option<Sdp>, pub candidate: Option<Candidato>, pub ice_restart: bool, pub tier: Option<String>, pub idle: bool, pub cloudflare: Option<bool> }
pub enum Papel { Broadcaster, Viewer }
pub enum Tipo { Offer, Answer, Ice, Stop, Resume, ReconnectRequest, Quality, Route, Outro(String) }
pub struct Sdp { pub tipo: String, pub sdp: String }                   // JSON: {"type":…,"sdp":…}
pub struct Candidato { pub candidate: String, pub sdp_mid: Option<String>, pub sdp_m_line_index: u32 }
pub fn ler(texto: &str) -> Option<DoServidor>;
pub fn escrever(m: &ParaServidor) -> String;

// niveis.rs
#[derive(Copy, Clone, PartialEq, Eq, Debug)] pub struct Nivel { pub largura: u32, pub altura: u32, pub fps: u32, pub kbps: u32 }
pub fn por_nome(tier: &str) -> Option<Nivel>;                         // "1080p60" etc., valores de lib/videoQuality.ts:56-70
pub fn escada(escolhido: Nivel, texto: bool) -> Vec<Nivel>;           // do maior para o menor
pub fn cobre(escada: &[Nivel], pedido: Nivel) -> usize;               // índice
```

- [ ] **Step 1: Testes que falham**

```rust
#[test] fn mensagens_no_formato_do_site() {
    let j: Value = from_str(&escrever(&ParaServidor::Join(Entrada{room:"priv-a-000001".into(),turnstile_token:Some("t".into()),captcha_pass:None,confirm_device:false,streamer_mode:false}))).unwrap();
    assert_eq!(j, json!({"type":"join","room":"priv-a-000001","turnstileToken":"t","confirmDevice":false,"streamerMode":false}));
    let s: Value = from_str(&escrever(&ParaServidor::Sharing(Ligado{screen:true,camera:false}))).unwrap();
    assert_eq!(s, json!({"type":"sharing","sharing":true,"screen":true,"camera":false,"files":[],"cameraEffects":false,"phoneCamera":false,"screens":1,"cameras":0}));
}
#[test] fn registro_nao_se_passa_por_outro_cliente() { /* chaves "device" e "fingerprint" ausentes; version == "native/0.0.0"; announcesLeave == true */ }
#[test] fn le_sinal_de_midia() {
    let m = ler(r#"{"type":"signal","from":"p1","data":{"channel":"screen","role":"viewer","kind":"quality","tier":"576p30","idle":true}}"#);
    // Signal, from p1, Tipo::Quality, tier Some("576p30"), idle true
}
#[test] fn desconhecida_nao_derruba() { assert!(matches!(ler(r#"{"type":"x-nova"}"#), Some(DoServidor::Outra(t)) if t == "x-nova")); assert!(ler("[").is_none()); }
#[test] fn escada_de_niveis() {
    let n = |t| por_nome(t).unwrap();
    assert_eq!(escada(n("1080p60"), false), [n("1080p60"), n("720p60"), n("576p30")]);
    assert_eq!(escada(n("1440p60"), false), [n("1440p60"), n("1080p60"), n("576p30")]);
    assert_eq!(escada(n("1080p60"), true),  [n("1080p60"), n("720p60"), n("576p30")]);
    assert_eq!(escada(n("1440p60"), true),  [n("1440p60"), n("1080p60"), n("720p60"), n("576p30")]);
    assert_eq!(escada(n("720p30"), false),  [n("720p30"), n("576p30")]);
}
#[test] fn miniatura_recebe_30_quadros() {
    let e = escada(por_nome("1080p60").unwrap(), false);
    assert_eq!(e[cobre(&e, por_nome("576p30").unwrap())].fps, 30);
    assert_eq!(cobre(&e, por_nome("720p60").unwrap()), 1);
    assert_eq!(cobre(&e, por_nome("1080p120").unwrap()), 0);
    assert_eq!(cobre(&e, por_nome("2160p120").unwrap()), 0);
}
```

- [ ] **Step 2:** `cargo test -p prova --lib`. Esperado: não compila.
- [ ] **Step 3:** implementar. Campos JSON em camelCase; `Outro` e `Outra` guardam só o nome do tipo; `Midia` serializa apenas campos presentes. O nível do meio copia os quadros do escolhido, limitado a 60.
- [ ] **Step 4:** mesmo comando. Esperado: 6 testes passam.
- [ ] **Step 5:** commit `prova: mensagens e níveis`.

---

### Task 3: Sessão, servidor falso e entrada na sala real

**Files:** Create `prova/src/{sessao.rs,main.rs}`, `prova/src/bin/servidor-falso.rs`, `prova/tests/{comum/mod.rs,sessao.rs}`

**Interfaces:**
- Consumes: `proto::*`; binário `golive-captcha`.
- Produces:

```rust
pub struct Config { pub url: String, pub nome: String, pub sala: String, pub captcha: Arc<dyn Fn() -> BoxFuture<'static, Result<String>> + Send + Sync>, pub tempos: Tempos }
pub struct Tempos { pub registro: Duration, pub espera_min: Duration, pub espera_max: Duration, pub conectar: Duration, pub repetir_qualidade: Duration }  // Default: 10 s, 1 s, 10 s, 15 s, 20 s
pub enum Evento { Entrou { eu: String, pessoas: Vec<Pessoa> }, Chegou(Pessoa), Saiu(String), Midia { de: String, dado: Midia }, PararVideo(String), Caiu, Recusado(String) }
pub struct Sessao;                                                     // clonável
impl Sessao {
    pub async fn abrir(c: Config) -> Result<(Sessao, mpsc::Receiver<Evento>)>;
    pub fn enviar(&self, para: &str, dado: Midia);
    pub fn ligado(&self, l: Ligado); pub fn mic(&self, on: bool);
    pub async fn sair(self);                                          // manda leave antes de fechar
}
```
- Produces: `servidor-falso --porta N [--endereco 127.0.0.1]`: responde `welcome`, `registered` (com `guestToken` na primeira vez), `room-state`, `peer-joined`, `peer-left`, repassa `signal`, guarda tudo que recebeu, e obedece a `{"type":"teste","acao":"derrubar"|"fechar-4000"|"fechar-4003"|"calar-register"|"pedir-captcha"|"recusar","reason":…}`. `GET /relatorio` devolve o que cada cliente mandou.
- Produces: `comum::{servidor() -> Servidor, chrome(url) -> Navegador}`. Os dois encerram o próprio processo no `Drop`. Chrome: `--headless=new --mute-audio --autoplay-policy=no-user-gesture-required --use-fake-device-for-media-stream --use-fake-ui-for-media-stream --disable-features=WebRtcHideLocalIpsWithMdns`, perfil temporário.

- [ ] **Step 1: Testes que falham** em `tests/sessao.rs`

```rust
entra_e_recebe_a_lista_de_pessoas            // Evento::Entrou; captcha chamado 1 vez
token_de_convidado_registra_de_novo_sem_entrar_duas_vezes   // relatório: 2 register, 1 join
sem_resposta_ao_register_tenta_de_novo       // Tempos::default().registro == 10 s; com 200 ms no teste, nova conexão
queda_reconecta_e_reanuncia                  // após "derrubar": Caiu, Entrou, e "sharing" e "mic" mandados outra vez
codigo_4000_e_4003_nao_reconectam            // Recusado("outra-conexao") e Recusado("banido"); 0 conexões novas em 10× espera_max
passe_dispensa_novo_captcha                  // room-state com captchaPass; reconexão usa o passe; captcha chamado 1 vez
passe_recusado_pede_um_captcha               // captcha-required após captchaPass: joga o passe fora e abre 1 captcha
token_recusado_nao_repete_sozinho            // captcha-required após turnstileToken: Recusado("captcha"), captcha chamado 1 vez no total
nome_recusado_nao_insiste                    // register-error retryable=false: Recusado("nome"), 0 conexões novas; true: tenta de novo com espera
outro_aparelho_nao_entra_sozinho             // join-error other-device vira Recusado("other-device")
anuncio_e_limites_param_o_video              // broadcast-ad-gate, guest-broadcast-limit, room-permission-denied viram PararVideo
sair_avisa_antes_de_fechar                   // última mensagem é "leave"
```

Os testes usam `Tempos` curtos, porque o relógio pausado do tokio não funciona com rede de verdade. Um teste à parte confere os valores de `Tempos::default()`.

- [ ] **Step 2:** `cargo test -p prova --test sessao`. Esperado: não compila.
- [ ] **Step 3:** implementar. Reconexão: teto `min(1 s × 2^n, 10 s)`, espera sorteada entre metade e o teto, `n` volta a zero ao registrar. Primeiro implementar o servidor falso, depois `sessao.rs`.
- [ ] **Step 4:** mesmo comando. Esperado: 13 testes passam.
- [ ] **Step 5:** `main.rs`, comando `prova entrar --sala <nome> [--url wss://apigolive.nemtudo.me/ws]`: imprime quantas pessoas há na sala e cada chegada ou saída, só com o nome.
- [ ] **Step 6 (oficial, manual):** a pessoa cria a sala `priv-prova-rede-NNNNNN` no site e fica nela. Rodar `prova entrar`. Esperado: o convidado "Prova Rust" aparece no site e some ao apertar Ctrl+C, sem ficar "fantasma". Repetir desligando a rede por 10 s: ele volta sozinho. **Critério de parada.** Anotar no relatório.
- [ ] **Step 7:** commit `prova: sessão, servidor falso e entrada em sala`.

---

### Task 4: Uma tela para um navegador

**Files:** Create `prova/src/{encoder.rs,hub.rs,emissor.rs}`, `prova/web/pagina.html`, `prova/tests/{hub.rs,envio.rs}`

**Interfaces:**
- Consumes: `Sessao`, `Midia`, `Nivel`.
- Produces:

```rust
// encoder.rs
pub enum Fonte { Teste, TesteParado, Tela { fd: OwnedFd, no: u32 }, Arquivo(PathBuf) }   // Teste: pattern=smpte. TesteParado: entrega 1 imagem e cala, como a tela real
pub struct Quadro { pub dados: gst::Buffer, pub chave: bool }          // H.264 byte-stream, um AU, SPS e PPS em cada chave
pub struct Codificador; impl Codificador { pub fn novo(f: Fonte, escada: &[Nivel], hub: Hub) -> Result<Self>; pub fn ativar(&self, nivel: usize, sim: bool); pub fn kbps(&self, nivel: usize, v: u32); pub fn pedir_chave(&self, nivel: usize); pub fn codificados(&self, nivel: usize) -> u64; }
pub enum FonteAudio { Teste, Sistema, Microfone }                      // Sistema: monitor da saída padrão
pub struct CodificadorAudio; impl CodificadorAudio { pub fn novo(f: FonteAudio, estereo: bool, hub: Hub) -> Result<Self>; }  // Opus 20 ms, Hub de 1 nível, todo Quadro com chave = true
// hub.rs, sem GStreamer na lógica
#[derive(Clone)] pub struct Hub; impl Hub { pub fn novo(niveis: usize) -> Self; pub fn ao_pedir_chave(&self, f: Box<dyn Fn(usize) + Send + Sync>); pub fn pedir_chave(&self, nivel: usize, agora: Instant); pub fn assinar(&self, nivel: usize) -> Assinatura; pub fn publicar(&self, nivel: usize, q: Quadro); }
pub struct Assinatura; impl Assinatura { pub fn mudar(&self, nivel: usize); pub fn pausar(&self, sim: bool); pub fn receber(&self) -> flume::Receiver<Quadro>; pub fn atual(&self) -> usize; pub fn pedir_chave(&self); }   // assinar, mudar e voltar de pausa já pedem
// emissor.rs
pub struct Emissor; impl Emissor { pub fn novo(canal: &str, para: &str, s: Sessao, ice: Ice, video: Option<Assinatura>, audio: Option<Assinatura>) -> Result<Self>; pub fn sinal(&self, m: Midia); pub fn banda_kbps(&self) -> Option<u32>; pub fn pedidos_de_imagem(&self) -> u64; pub fn estado(&self) -> Estado; pub fn fechar(self); }
pub enum Estado { Conectando, Ligado, Falhou }
pub struct Ice { pub stun: Option<String>, pub turn: Vec<String>, pub so_turn: bool }
```
- Produces: `pagina.html?host=H&porta=N&nome=X&papel=assistir|transmitir&codec=h264|qualquer`. Segue o contrato do site e manda a cada 500 ms ao servidor falso `{type:"relatorio", quadros, largura, altura, congelado_ms, faixas, streams, estereo, energia_audio, relay, atraso_av_ms, tem_h264}`. `tem_h264` vem de `RTCRtpReceiver.getCapabilities("video")`: sem ele o teste diz "navegador sem H.264", e não que o envio falhou.

- [ ] **Step 1: Testes que falham** em `tests/hub.rs`

```rust
assinante_novo_so_recebe_a_partir_de_um_quadro_chave
troca_de_nivel_espera_a_chave_do_nivel_novo      // antes dela, continua no antigo; nunca mistura
pausado_nao_recebe_e_volta_em_quadro_chave
assinante_lento_perde_ate_a_proxima_chave        // fila de 30 cheia: descarta e recomeça em chave; não bloqueia publicar()
assinar_mudar_e_voltar_pedem_chave
pedidos_de_chave_sao_espacados                   // 10 pedidos em 1 s: 1 chave já e outra no fim de 1 s; com 4 ou mais pessoas, 2,5 s; nenhum pedido se perde
```

- [ ] **Step 2:** `cargo test -p prova --test hub`. Esperado: não compila. Implementar `hub.rs`, repetir. Esperado: 6 passam.
- [ ] **Step 3: Testes que falham** em `tests/envio.rs`

```rust
chrome_recebe_1080p60                 // Teste, 10 s: largura 1920, ≥ 55 quadros/s, congelado_ms == 0
audio_e_video_no_mesmo_stream         // faixas == 2, streams == 1
som_e_imagem_juntos                   // clarão e bipe no mesmo instante, a cada 1 s: |atraso_av_ms| < 80
oferta_pede_retransmissao             // SDP com "nack", "rtx/90000", profile-level-id=42e01f e transport-cc
oferta_sai_antes_dos_candidatos       // ordem no relatório do servidor falso
candidato_adiantado_nao_se_perde      // servidor falso entrega ice antes de answer: conecta em < 5 s
quem_nao_responde_e_refeito           // sem answer: nova oferta depois de Tempos::conectar, a seguinte após ≥ 2 s
```

- [ ] **Step 4:** `cargo test -p prova --test envio`. Esperado: falham.
- [ ] **Step 5:** implementar `encoder.rs`: `fonte ! vapostproc ! video/x-raw(memory:VAMemory),format=NV12 ! vah264enc rate-control=cbr b-frames=0 key-int-max=600 ! video/x-h264,profile=constrained-baseline ! h264parse config-interval=-1 ! appsink`. Lados sempre pares. Codificador nasce a 1.500 kbps e vai ao alvo depois de 1,5 s; ao voltar de pausa, nasce um novo.
- [ ] **Step 6:** implementar `emissor.rs`: um pipeline por pessoa, `appsrc is-live=true ! rtph264pay pt=96 aggregate-mode=zero-latency ! capssetter caps="application/x-rtp,profile-level-id=(string)42e01f,level-asymmetry-allowed=(string)1" ! webrtcbin bundle-policy=max-bundle latency=0`. Um filtro de caps no lugar do `capssetter` não negocia: o codificador anuncia nível 4.2. No transceptor de vídeo, `do-nack=true` antes de `create-offer`; sem isso, cada pacote perdido custa uma imagem inteira. Todos os pipelines usam o mesmo relógio e o mesmo `base-time`, para som e imagem ficarem juntos. Mesmo `msid` nas duas entradas. Opus com `stereo=1;sprop-stereo=1` na oferta, menos no canal `mic`. Pedido de imagem que chega do navegador vira `Assinatura::pedir_chave`, e `Codificador::novo` se registra em `Hub::ao_pedir_chave`. Se a mudança de `sprop-parameter-sets` disparar nova negociação, retirar o campo das caps com uma sonda.
- [ ] **Step 7:** mesmo comando. Esperado: 7 passam.
- [ ] **Step 8:** commit `prova: uma tela para um navegador`.

---

### Task 5: Várias pessoas, uma codificação, e a tela real no site

**Files:** Create `prova/src/captura.rs`; Modify `prova/src/{main.rs,emissor.rs}`; Test `prova/tests/varios.rs`

**Interfaces:**
- Consumes: tudo da Tarefa 4; `spike-rust/src/main.rs:39-52` como referência do seletor de tela.
- Produces: `captura::escolher() -> Result<(OwnedFd, u32)>`; `struct Transmissao` com `pub async fn rodar(s: Sessao, ev: mpsc::Receiver<Evento>, f: Fonte, som: Option<FonteAudio>, escolhido: Nivel, texto: bool) -> Result<()>`, que abre e fecha um `Emissor` por pessoa, com 150 ms entre ofertas. Comando `prova transmitir --sala X --fonte tela|teste|arquivo [--som sistema|teste] [--nivel 1080p60] [--texto]`. No servidor oficial, `Ice` usa só `stun://stun.l.google.com:19302`: convidado não tem direito ao TURN do Go Live.

- [ ] **Step 1: Testes que falham**

```rust
duas_pessoas_uma_codificacao          // 2 Chromes, mesmo pedido: codificados(0) entre 55 e 62/s; os dois ≥ 55 quadros/s
nivel_sem_ninguem_nao_codifica        // codificados(1) == 0
quem_recarrega_volta                  // recarregar 1 página: imagem em < 3 s; Emissores vivos == 2
quem_chega_com_tela_parada_ve_imagem  // TesteParado, 2ª pessoa entra após 10 s: imagem em < 2 s
stop_e_resume                         // após stop, 0 quadros por 5 s; após resume, volta em < 2 s
moderador_recebe_e_nao_aparece        // pessoa com role "moderator": Emissor aberto, nome ausente do terminal
```

- [ ] **Step 2:** `cargo test -p prova --test varios`. Esperado: falham. Implementar. Tela parada: `pipewiresrc keepalive-time=200` repete o último quadro 5 vezes por segundo, e `videorate drop-only=true` só limita o máximo. O `videorate` sozinho não cria quadros sem entrada. `TesteParado` imita isso com um temporizador próprio de 200 ms no `appsrc`. Repetir. Esperado: 6 passam.
- [ ] **Step 3 (com a pessoa):** pedir para instalar: `sudo pacman -S --needed firefox coturn gst-plugin-rsrtp`.
- [ ] **Step 4:** repetir `duas_pessoas_uma_codificacao` com um Chrome e um Firefox (`firefox --headless --profile <temporário>`, com `media.volume_scale=0.0`). Esperado: os dois ≥ 55 quadros/s. Perfil novo do Firefox pode ainda estar baixando o H.264: esperar `tem_h264` por até 2 min.
- [ ] **Step 5 (oficial, manual, com a pessoa):** sala privada aberta no Chrome e no Firefox, com o som das abas desligado. `prova transmitir --fonte tela --som sistema`. Esperado: a tela aparece nos dois, nítida, com o medidor de som da aba se mexendo, por 10 minutos, sem congelar; o indicador de "mostrando a tela" acende no site; ao sair, some. Anotar no relatório, com a rota usada (direta ou não).
- [ ] **Step 6:** commit `prova: tela real para duas pessoas com uma codificação`.

---

### Task 6: Troca de nível, pausa e internet ruim

**Files:** Create `prova/src/adaptacao.rs`; Modify `prova/src/emissor.rs`; Test `prova/tests/adaptacao.rs`, `prova/tests/rede-ruim.sh`

**Interfaces (Produces):**

```rust
pub struct Adaptacao;                                                  // pura, relógio por parâmetro
impl Adaptacao { pub fn nova(escada: Vec<Nivel>, texto: bool, agora: Instant) -> Self;
  pub fn pedido(&mut self, n: Nivel, parado: bool);
  pub fn amostra(&mut self, agora: Instant, banda_kbps: Option<u32>, perdeu: bool) -> Decisao; }
pub struct Decisao { pub nivel: usize, pub pausado: bool }
pub fn teto_kbps(nivel: Nivel) -> u32;                                 // o do site: min(6000, max(2 × tabela, 6000 × tabela / 9000))
pub fn alvo_kbps(nivel: Nivel, bandas: &[Option<u32>]) -> u32;         // 85% da mais fraca, entre 60% da tabela e o teto
```

`perdeu` é verdadeiro quando chegou pedido de imagem (PLI ou FIR) da pessoa desde a última amostra, a cada 1 s. A spec fala em "quadros perdidos", mas o navegador não informa esse número a quem envia; o pedido de imagem é o sinal equivalente. A imagem inicial e a de troca de nível não contam.

- [ ] **Step 1: Testes que falham** (os números são da spec, seção "Enviar a tela")

```rust
nao_desce_nos_primeiros_8_s
desce_com_4_s_de_quadros_perdidos            // texto: 8 s
desce_na_hora_com_banda_abaixo_da_metade
sobe_so_depois_de_15_s_de_folga
subida_que_falha_dobra_a_espera_ate_5_min    // 15, 30, 60, 120, 240, 300, 300 s
texto_nao_passa_de_720p_por_falta_de_banda   // mas pedido 576p30 recebe 576p30
pedido_maior_vale_na_hora
teto_igual_ao_do_site                        // 1080p60: 6000; 720p60: 5000; 576p30: 2000
alvo_segue_o_mais_fraco                      // 1080p60: [None] == 6000; [None, 4000] == 3400; [None, 4000, 2000] == 3000 (piso)
```

- [ ] **Step 2:** `cargo test -p prova --lib adaptacao`. Esperado: não compila. Implementar, repetir. Esperado: 9 passam.
- [ ] **Step 3: Testes que falham** em `tests/adaptacao.rs`, com navegador: `troca_de_nivel_sem_travar` (1080 → 576 → 1080 trocando `quality`: nenhum congelamento acima de 500 ms) e `pausa_de_30_s_volta` (`idle` por 30 s: 0 quadros enviados; imagem em até 1 s depois).
- [ ] **Step 4:** ligar `Adaptacao` ao `Emissor`, com `rtpgccbwe` pelo sinal `request-aux-sender` e a extensão `transport-wide-cc` na oferta. Rodar `cargo test -p prova --test adaptacao`. Esperado: 2 passam.
- [ ] **Step 5:** `rede-ruim.sh`: roda o teste ignorado `uma_ruim_nao_estraga_a_outra` dentro de `unshare -r -n -m`, com `mount -t tmpfs t /run` antes de `ip netns add` e `lo` ligado em cada espaço, sem internet. O servidor falso escuta no endereço do `veth`. Cada Chrome roda em um espaço de rede próprio, ligado por um par `veth` (`10.9.1.0/24` e `10.9.2.0/24`), porque o Chrome ignora endereços `127.x`. `tc … tbf` limita só o segundo par a 1,5 Mbps. Só ali o Chrome usa `--no-sandbox`, que é preciso dentro do `unshare`. Esperado: a primeira mantém 1920 de largura e ≥ 55 quadros/s; a segunda cai para 1024 e mantém ≥ 25 quadros/s.
- [ ] **Step 6:** teste `troca_de_rede`: trocar o endereço do `veth` em uso por outro da mesma faixa. O `webrtcbin` 1.28 aceita `ice-restart=true` e ignora em silêncio (mesmo `ice-ufrag`), então o emissor refaz a conexão e manda oferta comum, **sem** `iceRestart: true`. Esperado: imagem volta em menos de 3 s após a troca.
- [ ] **Step 7:** commit `prova: troca de nível, pausa e rede ruim`.

---

### Task 7: Receber tela e microfone do navegador

**Files:** Create `prova/src/receptor.rs`; Modify `prova/src/main.rs`; Test `prova/tests/recepcao.rs`

**Interfaces (Produces):**

```rust
pub struct Receptor; impl Receptor { pub fn novo(canal: &str, de: &str, s: Sessao, ice: Ice, saida: SaidaAudio) -> Result<Self>; pub fn sinal(&mut self, m: Midia); pub fn qualidade(&self, n: Nivel, parado: bool); pub fn numeros(&self) -> Numeros; }
pub enum SaidaAudio { Nenhuma, Alto { alvo: String } }                // padrão: Nenhuma
pub struct Numeros { pub quadros: u64, pub largura: u32, pub energia_audio: f64, pub decodificador: String }
```

- [ ] **Step 1: Testes que falham**

```rust
recebe_tela_do_chrome                 // ≥ 25 quadros/s; decodificador contém "va"
recebe_microfone                      // energia_audio > 0; mono
resposta_repete_o_estereo             // oferta com stereo=1: resposta tem stereo=1 e sprop-stereo=1
h264_vem_primeiro_na_resposta         // e AV1 só aparece se houver vaav1dec
oferta_nova_descarta_a_antiga         // sem iceRestart: 1 conexão viva
reinicio_de_ice_do_site_recupera      // com iceRestart: se a resposta não trouxer ice-ufrag novo, fecha a conexão e manda resume, que no site sempre refaz do zero (useRoomMedia.ts:2760); imagem volta em < 5 s
candidato_antes_da_oferta_e_guardado
qualidade_repetida                    // a cada Tempos::repetir_qualidade e a cada faixa nova
```

- [ ] **Step 2:** `cargo test -p prova --test recepcao`. Esperado: falham. Implementar com `webrtcbin ! decodificador ! fakesink`. Repetir. Esperado: 8 passam.
- [ ] **Step 3 (oficial, manual, com a pessoa):** no site, mostrar uma aba e abrir o microfone. `prova assistir --sala X`. Esperado: o terminal mostra quadros e nível de áudio subindo quando a pessoa fala. Nada toca no computador. Anotar.
- [ ] **Step 4:** commit `prova: recebe tela e microfone`.

---

### Task 8: TURN e trinta microfones

**Files:** Test `prova/tests/{turn.rs,trinta.rs}`; Create `prova-rede/turn.conf`

- [ ] **Step 1:** teste `conecta_so_por_turn`: sobe `turnserver -c turn.conf` no IP da rede local, usuário e senha gerados na hora, `Ice { so_turn: true, .. }` e a página também com `iceTransportPolicy:"relay"`. Esperado: `relay == true` e ≥ 55 quadros/s em 1080p60 por 10 s, para envio e recepção. Repetir com `turn:…?transport=tcp`.
- [ ] **Step 2:** teste `aviso_de_rota`: o receptor por TURN manda `kind:"route"`; ao receber `route` com `cloudflare: true`, o emissor limita aquela pessoa a 4.000 kbps e 1080p60; com `false`, tira o limite. Os dois casos no teste.
- [ ] **Step 3:** teste ignorado `trinta_microfones`: 30 envios e 30 recepções no canal `mic` contra 30 pessoas simuladas em outro processo `prova`. Esperado: os 60 `Ligado` em até 15 s; por 60 s, processo abaixo de 60% de um núcleo e de 300 MB, sem conexão caída. Opus codificado uma vez só.
- [ ] **Step 4:** `cargo test -p prova --test turn && cargo test -p prova --release --test trinta -- --ignored`. Anotar os números. Se o limite de 30 não passar, medir 12 e 20 e anotar o maior que passa.
- [ ] **Step 5:** commit `prova: TURN e trinta microfones`.

---

### Task 9: Falar sem eco (com a pessoa)

**Files:** Modify `prova/src/{main.rs,receptor.rs,encoder.rs}`

- [ ] **Step 1:** comando `prova falar --sala X --eco gst|pipewire|nenhum`. `gst`: `webrtcdsp` no microfone e `webrtcechoprobe` antes da saída. `pipewire`: `libpipewire-module-echo-cancel` carregado só durante o processo.
- [ ] **Step 2:** teste automático `eco_medido`, sem alto-falante: um sinal de voz gravado entra na sonda e, com 80 ms de atraso e −10 dB, no microfone. Esperado: pelo menos 20 dB a menos na saída com `--eco gst` depois de 5 s, e voz sobreposta com perda menor que 3 dB.
- [ ] **Step 3 (oficial, manual, com a pessoa):** avisar antes que **vai sair som**. Outra pessoa, ou o celular da pessoa, na sala. Conversar 3 minutos com caixas de som em cada modo. Esperado: quem está do outro lado não se ouve de volta. Anotar qual modo ficou melhor.
- [ ] **Step 4:** commit `prova: conversa sem eco`.

---

### Task 10: Medir, comparar a imagem e decidir

**Files:** Create `prova/src/medidor.rs`, `prova-rede/medir.sh`, `prova-rede/comparar.sh`; Modify `prova-rede/RELATORIO.md`; Delete `spike-rust/`

**Interfaces (Produces):** `medidor::medir(segundos: u64) -> Medida { cpu_pct: f64, pss_mb: u64, gpu_pct: f64 }`, a partir de `/proc/self` como em `spike-rust/src/main.rs`.

- [ ] **Step 1:** `medir.sh`, em `--release`, 60 s por linha após 10 s de aquecimento, 3 vezes, usando a mediana. Pessoas simuladas em outro processo. A fonte é `Fonte::Arquivo`, lida pela GPU (`vah264dec`), com um segundo arquivo no papel de câmera em 720p30 e 576p30: gerar a imagem de teste gasta sozinho até 57% de um núcleo e falsearia o resultado. O script mostra também o custo só da fonte. Repetir a linha de 6 pessoas com `--fonte tela` **(com a pessoa)**, porque a captura real também custa; essa é a que vale para o critério de parada. Metas: 1 pessoa ≤ 20% e 180 MB; 6 pessoas ≤ 25% e 200 MB; assistir 1 tela e 3 câmeras ≤ 30% e 200 MB; chamada de 4 completa ≤ 45% e 250 MB. O script sai com erro e mostra a linha se passar. A meta "aberto, no Início" depende da interface e fica para a Fase 1.
- [ ] **Step 2:** `comparar.sh`: duas cenas de 20 s feitas com `ffmpeg` (vídeo em movimento e página de texto pequeno rolando), 1080p, com o número do quadro em uma faixa de quadrados pretos e brancos. Na mesma rede isolada da Tarefa 6, com 10, 3 e 1,5 Mbps, comparar **a prova** com **um Chrome transmitindo com os parâmetros do site** (teto de `encoderCeilingKbps(nível, 6000)`, H.264 e AV1). A página receptora salva 60 quadros numerados e o `ffmpeg` calcula o PSNR contra o original.
- [ ] **Step 3:** rodar os dois. Esperado, pela spec: no máximo 10% menos quadros e 1,5 dB a menos em cada caso. Se só o texto a 1,5 Mbps falhar, registrar "AV1 entra na Fase 1".
- [ ] **Step 4 (oficial, manual, com a pessoa):** a pessoa mostra a mesma tela pelo app oficial e pela prova, alternando, e diz qual parece melhor. O Chrome do Step 2 imita o site, mas não é o app oficial; o relatório precisa dizer isso.
- [ ] **Step 5:** `RELATORIO.md`: as 8 perguntas da Fase 0, cada uma com resposta, número medido, comando que repete e o que ficou sem prova. No fim, a decisão: caminho A, caminho B ou parar. Atualizar a spec com as metas corrigidas.
- [ ] **Step 6:** revisão independente do relatório e do código com `superpowers:requesting-code-review`; corrigir o que for real.
- [ ] **Step 7:** apagar `spike-rust/` e commitar `prova: relatório e decisão da Fase 0`.
