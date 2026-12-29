//! The Backloggd sign-in window: Backloggd's official sign-in page on
//! `backloggd.com/users/sign_in` in an incognito native WebView (WebKitGTK,
//! WKWebView, or WebView2) with popup support for OAuth providers.
//!
//! Because Backloggd sets an anonymous `_backloggd_session` cookie even before
//! login, this window verifies authentication by checking for the logged-in
//! `a[href*="/users/sign_out"]` link once navigation leaves `/users/sign_in`.
//! Only when authenticated does it read `_backloggd_session` through `wry`'s
//! native cookie manager (including `HttpOnly` cookies), print
//! `{"text": "<cookie_value>"}` to stdout, and exit 0. Closing the window
//! without signing in exits 2.
//!
//! Usage: irori-sign-in --backloggd-account [--url <url>] [--title <window title>]

use std::io::Write as _;
use std::time::Instant;

use anyhow::{Context as _, Result, bail};
use serde_json::json;
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::{PageLoadEvent, WebView, WebViewBuilder};

use crate::{CANCELLED, RECHECK};

/// First argument that runs the Backloggd web sign-in window.
pub const BACKLOGGD_ACCOUNT_FLAG: &str = "--backloggd-account";

const DEFAULT_URL: &str = "https://backloggd.com/users/sign_in";
const COOKIE_URL: &str = "https://backloggd.com/";
const TRUSTED_HOSTS: &[&str] = &["backloggd.com", "www.backloggd.com"];
const IPC_AUTHED: &str = "backloggd_authed";

/// Runs inside the page on load / periodic checks. Exits early on non-Backloggd
/// hosts (e.g. during OAuth) or while still on sign-in/sign-up/password pages.
/// Posts `backloggd_authed` over IPC once the logged-in sign-out link is present.
const CHECK_AUTH_SCRIPT: &str = r#"(() => {
  if (window.__iroriBlAuthed) return;
  const host = (location.hostname || "").toLowerCase();
  if (host !== "backloggd.com" && host !== "www.backloggd.com") return;
  const path = (location.pathname || "").toLowerCase();
  if (path.startsWith("/users/sign_in") || path.startsWith("/users/sign_up") || path.startsWith("/users/password") || path.startsWith("/users/auth")) return;
  const signOut = document.querySelector('a[href*="/users/sign_out"]');
  if (signOut) {
    window.__iroriBlAuthed = true;
    try { window.ipc.postMessage("backloggd_authed"); } catch (_) {}
  }
})();"#;

#[derive(Debug, PartialEq, Eq)]
struct Args {
    url: String,
    title: String,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Args> {
    let (mut url, mut title) = (None, None);
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        let value = |it: &mut dyn Iterator<Item = String>| {
            it.next().with_context(|| format!("{arg} needs a value"))
        };
        match arg.as_str() {
            "--url" => url = Some(value(&mut it)?),
            "--title" => title = Some(value(&mut it)?),
            other => bail!("unknown argument {other}"),
        }
    }
    let url = url.unwrap_or_else(|| DEFAULT_URL.into());
    if !is_trusted(&url) {
        bail!("--url must be an https address on Backloggd");
    }
    Ok(Args {
        url,
        title: title.unwrap_or_else(|| "Sign in to Backloggd".into()),
    })
}

fn host_of(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let authority = rest.split_once(['/', '?', '#']).map_or(rest, |(a, _)| a);
    if authority.is_empty() || authority.contains(['@', ':', '\\']) {
        return None;
    }
    Some(authority.to_ascii_lowercase())
}

fn is_trusted(url: &str) -> bool {
    host_of(url).is_some_and(|host| TRUSTED_HOSTS.contains(&host.as_str()))
}

fn read_session_cookie(webview: &WebView) -> Option<String> {
    let cookies = webview.cookies_for_url(COOKIE_URL).ok()?;
    let value = cookies
        .iter()
        .find(|c| c.name() == "_backloggd_session")
        .map(|c| c.value().trim().to_owned())?;
    if value.len() < 16 {
        return None;
    }
    Some(value)
}

#[derive(Debug)]
enum PageEvent {
    Loaded,
    Authenticated,
}

pub(crate) fn main(args: impl IntoIterator<Item = String>) -> u8 {
    let args = match parse_args(args) {
        Ok(args) => args,
        Err(e) => {
            eprintln!("irori-sign-in: {e:#}");
            return 1;
        }
    };
    match run(args) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("irori-sign-in: {e:#}");
            1
        }
    }
}

fn run(args: Args) -> Result<()> {
    let event_loop = EventLoopBuilder::<PageEvent>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title(&args.title)
        .with_inner_size(LogicalSize::new(560., 760.))
        .with_min_inner_size(LogicalSize::new(400., 520.))
        .build(&event_loop)
        .context("opening the Backloggd sign-in window")?;

    let loaded = event_loop.create_proxy();
    let ipc_proxy = event_loop.create_proxy();
    let builder = WebViewBuilder::new()
        .with_url(&args.url)
        .with_incognito(true)
        .with_ipc_handler(move |req| {
            if req.body() == IPC_AUTHED {
                let _ = ipc_proxy.send_event(PageEvent::Authenticated);
            }
        })
        .with_on_page_load_handler(move |event, _| {
            if matches!(event, PageLoadEvent::Finished) {
                let _ = loaded.send_event(PageEvent::Loaded);
            }
        })
        .with_new_window_req_handler(crate::popups::handler());

    #[cfg(target_os = "linux")]
    let webview = {
        use tao::platform::unix::WindowExtUnix as _;
        use wry::WebViewBuilderExtUnix as _;
        let vbox = window
            .default_vbox()
            .context("the sign-in window has no container")?;
        builder.build_gtk(vbox)?
    };
    #[cfg(not(target_os = "linux"))]
    let webview = builder.build(&window)?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::WaitUntil(Instant::now() + RECHECK);
        match event {
            Event::UserEvent(PageEvent::Authenticated) => {
                if let Some(cookie) = read_session_cookie(&webview) {
                    let line = json!({ "text": cookie }).to_string();
                    let mut out = std::io::stdout().lock();
                    let _ = writeln!(out, "{line}");
                    let _ = out.flush();
                    std::process::exit(0);
                }
            }
            Event::NewEvents(StartCause::ResumeTimeReached { .. })
            | Event::UserEvent(PageEvent::Loaded) => {
                let _ = webview.evaluate_script(CHECK_AUTH_SCRIPT);
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                std::process::exit(i32::from(CANCELLED));
            }
            _ => {}
        }
    })
}
