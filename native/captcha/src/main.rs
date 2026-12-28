//! Abre uma página oficial do Go Live, a do captcha ou a de login, e imprime o que ela entrega.
//! Não resolve, não repete e não guarda nada.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod login;
mod mensagem;
mod prazo;

use mensagem::{Msg, ler, pode_navegar, so_o_site};
use prazo::Prazo;
use std::time::{Duration, Instant};
use tao::{
    dpi::LogicalSize,
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{UserAttentionType, WindowBuilder},
};
#[cfg(target_os = "linux")]
use tao::platform::unix::WindowExtUnix;
use wry::{WebContext, WebViewBuilder};
#[cfg(target_os = "linux")]
use wry::WebViewBuilderExtUnix;

const PAGINA: &str = "https://golive.nemtudo.me/desktop/captcha";
/// A página fala com o WebView2; no Linux esta ponte faz o papel dele.
#[cfg(target_os = "linux")]
const PONTE: &str = "window.chrome = window.chrome || {};
window.chrome.webview = { postMessage: (m) => window.ipc.postMessage(m) };";

/// A verificação quase sempre termina sozinha, e a janela cobria o jogo de quem estava transmitindo. Ela só aparece
/// quando a página pede um clique ou demora mais que isto.
const ESCONDIDA: Duration = Duration::from_secs(12);

const SAIDA_ERRO: i32 = 2;
const SAIDA_EXPIROU: i32 = 3;
const SAIDA_SEM_CHAVE: i32 = 4;
const SAIDA_FECHOU: i32 = 5;

fn uso() -> ! {
    eprintln!(
        "uso: golive-captcha <--entrar | --action join_room> [--lang pt|en|es] [--theme light|dark] [--sem-filtro] [--junto]"
    );
    std::process::exit(64);
}

/// Aceita só os valores conhecidos: eles entram no endereço da página.
fn escolher<'a>(valor: Option<String>, aceitos: &[&'a str]) -> &'a str {
    let Some(valor) = valor else { uso() };
    aceitos
        .iter()
        .find(|a| **a == valor)
        .copied()
        .unwrap_or_else(|| uso())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (mut acao, mut lingua, mut tema, mut filtro, mut junto) = (None, "pt", "light", true, false);
    let mut entrar = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--action" => acao = Some(escolher(args.next(), &["join_room"])),
            "--lang" => lingua = escolher(args.next(), &["pt", "en", "es"]),
            "--theme" => tema = escolher(args.next(), &["light", "dark"]),
            "--entrar" => entrar = true,
            "--sem-filtro" => filtro = false,
            "--junto" => junto = true,
            _ => uso(),
        }
    }
    let (titulo, tamanho, endereco) = match acao {
        None if entrar => ("Go Live: entrar na conta", LogicalSize::new(500.0, 760.0), login::pagina()),
        Some(acao) if !entrar => (
            "Go Live: verificação",
            LogicalSize::new(420.0, 220.0),
            format!("{PAGINA}?action={acao}&lang={lingua}&theme={tema}"),
        ),
        _ => uso(),
    };
    if junto {
        // Quem abriu desistiu ou fechou: esta janela não fica para trás.
        std::thread::spawn(|| {
            let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
            std::process::exit(SAIDA_FECHOU);
        });
    }

    let laco = EventLoopBuilder::<Msg>::with_user_event().build();
    let janela = WindowBuilder::new()
        .with_title(titulo)
        .with_inner_size(tamanho)
        .with_visible(entrar)
        .with_focused(entrar)
        .build(&laco)?;
    let aviso = laco.create_proxy();
    // O WebView2 guardaria isto ao lado do programa, onde não dá para escrever.
    let pasta = std::env::temp_dir().join("golive-verificacao");
    let mut contexto = WebContext::new(cfg!(windows).then_some(pasta));
    let pagina = WebViewBuilder::new_with_web_context(&mut contexto).with_incognito(true);
    #[cfg(target_os = "linux")]
    let pagina = pagina.with_initialization_script(PONTE);
    let pagina = if entrar { pagina.with_initialization_script(login::roteiro()) } else { pagina };
    let pagina = pagina
        .with_ipc_handler(move |req| {
            let m = if entrar { login::ler(&req.uri().to_string(), req.body()) } else { ler(req.body()) };
            if let Some(m) = m {
                let _ = aviso.send_event(m);
            }
        })
        .with_navigation_handler(move |url| {
            let pode = !filtro || if entrar { login::pode_navegar(&url) } else { pode_navegar(&url) };
            if !pode {
                eprintln!("navegação barrada: {}", so_o_site(&url));
            }
            pode
        })
        .with_url(endereco);
    #[cfg(target_os = "linux")]
    let pagina = pagina.build_gtk(janela.default_vbox().ok_or("janela sem área para a página")?)?;
    #[cfg(windows)]
    let pagina = pagina.build(&janela)?;

    // No Linux o `tao` não acorda sozinho na hora marcada por `WaitUntil`: sem isto uma página muda esperaria para sempre.
    let relogio = laco.create_proxy();
    std::thread::spawn(move || {
        while relogio.send_event(Msg::Relogio).is_ok() {
            std::thread::sleep(Duration::from_secs(1));
        }
    });

    let mut prazo = Prazo::novo(Instant::now());
    let mut mostrar_em = (!entrar).then(|| Instant::now() + ESCONDIDA);
    laco.run(move |evento, _, fluxo| {
        let _ = &pagina;
        let pede = matches!(evento, Event::UserEvent(Msg::Interativo));
        if mostrar_em.is_some_and(|m| pede || Instant::now() >= m) {
            mostrar_em = None;
            janela.set_visible(true);
            janela.request_user_attention(Some(UserAttentionType::Informational));
        }
        let acordar = |p: &Prazo| ControlFlow::WaitUntil(mostrar_em.map_or(p.fim(), |m| m.min(p.fim())));
        let saida = match evento {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) | Event::UserEvent(Msg::Relogio)
                if !entrar && Instant::now() >= prazo.fim() =>
            {
                match prazo.motivo() {
                    Some(c) => {
                        eprintln!("a página não se recuperou do erro {c}");
                        SAIDA_ERRO
                    }
                    None => {
                        eprintln!("tempo esgotado");
                        SAIDA_EXPIROU
                    }
                }
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                eprintln!("janela fechada");
                SAIDA_FECHOU
            }
            Event::UserEvent(m) => match m {
                Msg::Token(t) => {
                    println!("{}", serde_json::json!({ "token": t }));
                    0
                }
                Msg::Interativo => {
                    eprintln!("a página pediu um clique");
                    prazo.interativo();
                    *fluxo = acordar(&prazo);
                    return;
                }
                Msg::Relogio => return,
                Msg::InterativoFim => return eprintln!("clique feito"),
                Msg::Expirou => {
                    eprintln!("a verificação expirou");
                    SAIDA_EXPIROU
                }
                Msg::Erro(c) => {
                    eprintln!("erro da página: {c}; esperando ela tentar de novo");
                    prazo.erro(c, Instant::now());
                    *fluxo = acordar(&prazo);
                    return;
                }
                Msg::SemChave => {
                    eprintln!("o site está sem captcha configurado");
                    SAIDA_SEM_CHAVE
                }
            },
            _ => {
                // Digitar a senha leva o tempo que levar; a verificação, não.
                *fluxo = if entrar { ControlFlow::Wait } else { acordar(&prazo) };
                return;
            }
        };
        *fluxo = ControlFlow::ExitWithCode(saida);
    });
}
