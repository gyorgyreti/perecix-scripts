//! The window of a script's own, for `page.show(html, data)`: what the script draws there with plain HTML, CSS and JavaScript.
//! The app gives it the look of Perecix, takes the data there, and brings back what the user has made of it.
//!
//! The page is shut in. It reaches neither the net, nor the files, nor the app (so neither the Safe): its policy lets it load
//! nothing, it can't leave its address or open another window, and the app refuses every command from it. WebKit connects to where
//! a link or a new address points before any of these is asked: that goes to a proxy that is not there, so not even the name of
//! the other computer gets out. (On a Mac this computer itself is not behind the proxy, so such an empty connection reaches it.)
//! It can say two things, to `serve`: what it gives back, and that it is closed.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use parking_lot::Mutex;
use scripts_core::engine::{Act, ActError};
use serde_json::{json, Value};
use tauri::http::{Method, Request, Response, StatusCode};
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Manager, Runtime, Url, WebviewUrl, WebviewWindowBuilder};

use crate::state::AppState;
use crate::windows;

const LABEL: &str = "page-";
pub const SCHEME: &str = "script-page";
/// Of the HTML, and of the data in either direction.
const LARGEST: usize = 20 << 20;
/// Nothing listens there.
const NOWHERE: &str = "127.0.0.1:1";

static COUNT: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, PartialEq)]
enum Said {
    /// It is the user's turn.
    Nothing,
    Done(Value),
    Closed,
    /// The script has got it, and works on.
    Heard,
}

struct Page {
    label: String,
    /// Another at everything shown: what an earlier page says late is not heard.
    number: u64,
    nonce: String,
    document: String,
    said: Said,
}

/// By the id of the run; a run has one window at most.
#[derive(Default)]
pub struct Pages(Mutex<HashMap<String, Page>>);

pub fn is_page(label: &str) -> bool {
    label.starts_with(LABEL)
}

fn random() -> Result<String, ActError> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|e| ActError::new(e.to_string()))?;
    Ok(b.iter().map(|b| format!("{b:02x}")).collect())
}

/// Shows it, and waits until the user is ready with it. Null: they have closed the window.
pub fn show(app: &AppHandle, act: &Act, m: &Value) -> Result<Value, ActError> {
    if act.step.is_none() {
        return Err(ActError::new("page.show works only inside a step"));
    }
    let html = m["html"].as_str().unwrap_or_default();
    let data = m["data"].to_string();
    if html.len() > LARGEST || data.len() > LARGEST {
        return Err(ActError::new("this is too much for a window"));
    }
    let (run, nonce, name) = (act.run_id(), random()?, act.meta().name.clone());
    let st = app.state::<AppState>();
    let (label, number, there) = {
        let mut all = st.pages.0.lock();
        let old = all.get(&run);
        if old.is_some_and(|p| p.said == Said::Nothing) {
            return Err(ActError::new("the window of the script already shows something, and waits for the user"));
        }
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let window = old.filter(|p| p.said != Said::Closed).and_then(|p| app.get_webview_window(&p.label));
        let label = window.as_ref().map_or_else(|| format!("{LABEL}{run}-{number}"), |w| w.label().into());
        let theme = st.settings.lock().theme.clone();
        let document = document(&name, st.lang().code(), &theme, html, &data, number, &nonce, &json!({ "works": st.tr("page_works"), "waits": st.tr("page_waits") }));
        all.insert(run.clone(), Page { label: label.clone(), number, nonce, document, said: Said::Nothing });
        (label, number, window)
    };
    let url: Url = format!("{SCHEME}://localhost/{number}").parse().map_err(|_| ActError::new("no address"))?;
    let opened = match there {
        // Here the address is taken as it is; at opening it is Tauri that writes it in the way of Windows.
        Some(w) if cfg!(windows) => w.navigate(format!("http://{SCHEME}.localhost/{number}").parse().map_err(|_| ActError::new("no address"))?),
        Some(w) => w.navigate(url),
        None => open(app, &label, &name, url, (m["width"].as_f64().unwrap_or(1000.0), m["height"].as_f64().unwrap_or(740.0))),
    };
    if let Err(e) = opened {
        over(app, &run);
        return Err(ActError::new(format!("the window could not be opened: {e}")));
    }
    let heard = || st.pages.0.lock().get(&run).is_none_or(|p| p.said != Said::Nothing);
    let waited = act.hold("page", heard);
    let said = {
        let mut all = st.pages.0.lock();
        match all.get_mut(&run) {
            Some(p) if matches!(p.said, Said::Done(_)) => std::mem::replace(&mut p.said, Said::Heard),
            _ => Said::Closed,
        }
    };
    waited?;
    match said {
        Said::Done(v) => Ok(json!({ "data": v })),
        // Also if the step has run out of its time.
        _ => {
            over(app, &run);
            act.event("page-closed", None);
            Ok(Value::Null)
        }
    }
}

fn open(app: &AppHandle, label: &str, name: &str, url: Url, size: (f64, f64)) -> tauri::Result<()> {
    windows::in_dock(app, !windows::QUIET);
    #[allow(unused_mut)]
    let mut b = WebviewWindowBuilder::new(app, label, WebviewUrl::CustomProtocol(url))
        // Whose it is can always be seen.
        .title(format!("{name} – Perecix Scripts"))
        .inner_size(size.0.clamp(320.0, 4000.0), size.1.clamp(200.0, 4000.0))
        .prevent_overflow()
        .center()
        .focused(!windows::QUIET)
        .incognito(true)
        .general_autofill_enabled(false)
        .on_navigation(ours)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, _| false)
        // It goes around the proxy, and no policy of a page is for it.
        .initialization_script_for_all_frames("for (const k of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'RTCDataChannel', 'WebTransport']) delete window[k];");
    #[cfg(target_os = "macos")]
    {
        b = b.proxy_url(format!("http://{NOWHERE}").parse().expect("an address"));
    }
    #[cfg(windows)]
    {
        // Another browser than that of the app's own windows: these hold for all windows of one.
        b = b.data_directory(app.path().app_local_data_dir()?.join("pages")).additional_browser_args(&format!(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --proxy-server=http://{NOWHERE} --proxy-bypass-list=<-loopback> --dns-prefetch-disable --force-webrtc-ip-handling-policy=disable_non_proxied_udp"
        ));
    }
    let w = b.build()?;
    if !windows::QUIET {
        let _ = w.set_focus();
    }
    let (app, label) = (app.clone(), label.to_string());
    w.on_window_event(move |ev| {
        if let tauri::WindowEvent::Destroyed = ev {
            if let Some(p) = app.state::<AppState>().pages.0.lock().values_mut().find(|p| p.label == label && !matches!(p.said, Said::Done(_))) {
                p.said = Said::Closed;
            }
            windows::closed(&app, &label);
        }
    });
    Ok(())
}

/// The only address the window may be at. (On Windows it is written as `http://script-page.localhost`.)
fn ours(url: &Url) -> bool {
    url.scheme() == SCHEME && url.host_str() == Some("localhost") || url.scheme() == "http" && url.host_str() == Some("script-page.localhost") && url.port().is_none()
}

/// The run is over, or the window is not needed: it goes with what was in it.
pub fn over(app: &AppHandle, run: &str) {
    let gone = app.state::<AppState>().pages.0.lock().remove(run);
    if let Some(w) = gone.and_then(|p| app.get_webview_window(&p.label)) {
        let _ = w.destroy();
    }
}

/// While the script works on what it has got, its window tells if the run has stopped and waits for the user elsewhere.
pub fn follow(app: &AppHandle, run: &str, waits: bool) {
    let label = app.state::<AppState>().pages.0.lock().get(run).filter(|p| p.said == Said::Heard).map(|p| p.label.clone());
    if let Some(w) = label.and_then(|l| app.get_webview_window(&l)) {
        let _ = w.eval(format!("document.documentElement.toggleAttribute('data-waits', {waits})"));
    }
}

#[tauri::command(async)]
pub fn show_page(app: AppHandle, run: String) {
    let label = app.state::<AppState>().pages.0.lock().get(&run).map(|p| p.label.clone());
    if let Some(w) = label.and_then(|l| app.get_webview_window(&l)) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Everything the window can ask for.
pub fn serve<R: Runtime>(app: &AppHandle<R>, label: &str, req: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let no = |code: StatusCode| Response::builder().status(code).body(Vec::new()).unwrap_or_default();
    let (Some(st), true) = (app.try_state::<AppState>(), is_page(label)) else { return no(StatusCode::FORBIDDEN) };
    let path = req.uri().path();
    if path == "/page.css" {
        let css = app.asset_resolver().get("page.css".into()).map(|a| a.bytes).unwrap_or_default();
        return Response::builder().header("Content-Type", "text/css; charset=utf-8").header("Cache-Control", "no-store").body(css).unwrap_or_default();
    }
    let mut all = st.pages.0.lock();
    let Some(p) = all.values_mut().find(|p| p.label == label) else { return no(StatusCode::NOT_FOUND) };
    let n = p.number;
    if req.method() == Method::GET && path == format!("/{n}") {
        return Response::builder()
            .header("Content-Type", "text/html; charset=utf-8")
            .header("Content-Security-Policy", policy(&p.nonce))
            .header("X-DNS-Prefetch-Control", "off")
            .header("Referrer-Policy", "no-referrer")
            .header("Permissions-Policy", "camera=(), microphone=(), geolocation=(), display-capture=(), clipboard-read=()")
            .header("Cache-Control", "no-store")
            .body(p.document.clone().into_bytes())
            .unwrap_or_default();
    }
    if req.method() != Method::POST || p.said != Said::Nothing || req.body().len() > LARGEST {
        return no(StatusCode::NOT_FOUND);
    }
    p.said = if path == format!("/close/{n}") {
        Said::Closed
    } else if path == format!("/done/{n}") {
        let Ok(v) = serde_json::from_slice(req.body()) else { return no(StatusCode::BAD_REQUEST) };
        Said::Done(v)
    } else {
        return no(StatusCode::NOT_FOUND);
    };
    no(StatusCode::NO_CONTENT)
}

/// Only the `<script>`s of the script's own HTML run, not what gets into the page with the data.
fn policy(nonce: &str) -> String {
    format!("default-src 'none'; script-src 'nonce-{nonce}'; style-src 'self' 'unsafe-inline'; img-src data: blob:; font-src data:; connect-src 'self'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'")
}

#[allow(clippy::too_many_arguments)]
fn document(name: &str, lang: &str, theme: &str, html: &str, data: &str, number: u64, nonce: &str, texts: &Value) -> String {
    let name = name.replace('&', "&amp;").replace('<', "&lt;");
    // Nothing in the data can end the script it stands in.
    let data = data.replace('<', "\\u003c").replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029");
    format!(
        "<!doctype html>\n<html lang=\"{lang}\">\n<head>\n<meta charset=\"utf-8\">\n<title>{name}</title>\n<link rel=\"stylesheet\" href=\"/page.css\">\n<script nonce=\"{nonce}\">({})({data}, {}, {number}, {texts});</script>\n</head>\n<body>\n{}\n</body>\n</html>\n",
        include_str!("page.js").trim_end(),
        json!(theme),
        with_nonce(html, nonce),
    )
}

/// The script's own `<script>`s get the word by which they may run.
fn with_nonce(html: &str, nonce: &str) -> String {
    const TAG: &str = "<script";
    let small = html.to_ascii_lowercase();
    let (mut out, mut from) = (String::with_capacity(html.len() + 100), 0);
    for (at, _) in small.match_indices(TAG) {
        let end = at + TAG.len();
        if small[end..].starts_with(|c: char| c == '>' || c == '/' || c.is_ascii_whitespace()) {
            out += &html[from..end];
            out += &format!(" nonce=\"{nonce}\"");
            from = end;
        }
    }
    out + &html[from..]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_scripts_of_the_page_may_run() {
        assert_eq!(with_nonce("é<Script>1</script><script\nsrc=x><scripts><b>", "N"), "é<Script nonce=\"N\">1</script><script nonce=\"N\"\nsrc=x><scripts><b>");
        let d = document("A<b", "hu", "dark", "<p>", &json!({ "x": "</script><script>alert(1)" }).to_string(), 3, "N", &json!({}));
        assert_eq!(d.matches("<script").count(), 1, "{d}");
        assert!(d.contains("<title>A&lt;b</title>") && d.contains("\\u003c/script>\\u003cscript>"), "{d}");
    }

    #[test]
    fn the_window_stays_at_its_address() {
        let ours = |u: &str| ours(&u.parse().unwrap());
        assert!(ours("script-page://localhost/1") && ours("http://script-page.localhost/1"));
        for other in ["https://example.com/", "http://localhost/1", "http://script-page.localhost.example.com/", "http://script-page.localhost:81/", "file:///etc/passwd", "about:blank", "tauri://localhost/", "data:text/html,x", "https://script-page.localhost/"] {
            assert!(!ours(other), "{other}");
        }
    }
}
