//! Google sign-in (OAuth desktop client, PKCE, callback to 127.0.0.1) and Drive's hidden app folder (`drive.appdata`):
//! the app sees nothing else of the Drive. What is merged and how is in `scripts_core::sync`. Taken from Perecix Notes.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use parking_lot::Mutex;
use scripts_core::seal::Key;
use scripts_core::sync::{Drive, Failed, Outcome, RemoteFile, FILE_NAME};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::Notify;

use crate::state::AppState;

const SCOPE_DRIVE: &str = "https://www.googleapis.com/auth/drive.appdata";
/// Without changes it checks this often whether the file on Drive was modified; after a change more often at first,
/// so that work continued on the other computer gets over soon.
const IDLE: u64 = 30;
const BURST: [u64; 10] = [2, 2, 2, 3, 3, 5, 5, 10, 10, 15];

struct Addresses {
    auth: String,
    token: String,
    files: String,
    upload: String,
}

#[cfg(not(feature = "drive"))]
fn at() -> Addresses {
    Addresses {
        auth: "https://accounts.google.com/o/oauth2/v2/auth".into(),
        token: "https://oauth2.googleapis.com/token".into(),
        files: "https://www.googleapis.com/drive/v3/files".into(),
        upload: "https://www.googleapis.com/upload/drive/v3/files".into(),
    }
}
/// For tests only: a made-up Google on this computer. The real one is never asked.
#[cfg(feature = "drive")]
fn at() -> Addresses {
    let g = std::env::var("PERECIX_SCRIPTS_GOOGLE").unwrap_or("http://127.0.0.1:9".into());
    Addresses { auth: format!("{g}/auth"), token: format!("{g}/token"), files: format!("{g}/files"), upload: format!("{g}/upload") }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Status {
    /// This build has a Google client.
    pub available: bool,
    pub signed_in: bool,
    pub need_relogin: bool,
    pub email: String,
    /// The user has said which scripts may go; nothing goes or comes before that.
    pub chosen: bool,
    /// What is on Drive opens only with the code that another computer shows.
    pub need_code: bool,
    pub busy: bool,
    /// Empty if there is no error.
    pub error: String,
    /// Seconds since 1970, 0 if there has been none since this start.
    pub last: u64,
}

pub struct Sync {
    pub scripts: scripts_core::sync::Sync,
    notify: Notify,
    status: Mutex<Status>,
    access: Mutex<Option<(String, Instant)>>,
    /// Syncing, signing in and signing out can't run at the same time.
    gate: tokio::sync::Mutex<()>,
}

impl Sync {
    pub fn new(own: &std::path::Path) -> Self {
        Self { scripts: scripts_core::sync::Sync::new(own), notify: Notify::default(), status: Mutex::default(), access: Mutex::default(), gate: tokio::sync::Mutex::default() }
    }
    /// Something has changed here.
    pub fn changed(&self) {
        self.scripts.dirty.store(true, Ordering::SeqCst);
        self.notify.notify_one();
    }
    pub fn status(&self) -> Status {
        Status { chosen: self.scripts.chosen(), ..self.status.lock().clone() }
    }
}

#[derive(Debug)]
pub enum Error {
    Offline,
    Auth,
    Http(u16),
}

impl From<reqwest::Error> for Error {
    fn from(_: reqwest::Error) -> Self {
        Error::Offline
    }
}

type Round = Result<Outcome, Failed<Error>>;

// ---- The client and the keychain

#[derive(Clone, Deserialize)]
struct Client {
    client_id: String,
    client_secret: String,
}

fn parse_client(raw: &str) -> Option<Client> {
    #[derive(Deserialize)]
    struct File {
        installed: Client,
    }
    serde_json::from_str::<File>(raw).ok().map(|f| f.installed)
}

fn client() -> Option<Client> {
    if cfg!(feature = "drive") {
        return std::env::var("PERECIX_SCRIPTS_GOOGLE").is_ok().then(|| Client { client_id: "made-up".into(), client_secret: "made-up".into() });
    }
    option_env!("GOOGLE_CLIENT_JSON").and_then(parse_client)
}

/// Where the sign-in and the key of the encryption are kept: the system's own keychain.
#[cfg(not(feature = "drive"))]
mod keychain {
    use super::AppHandle;

    fn entry(what: &str) -> Option<keyring::Entry> {
        keyring::Entry::new("Perecix Scripts", what).ok()
    }
    pub fn read(_: &AppHandle, what: &str) -> Option<String> {
        entry(what)?.get_password().ok()
    }
    pub fn write(_: &AppHandle, what: &str, t: &str) -> bool {
        entry(what).is_some_and(|e| e.set_password(t).is_ok() && e.get_password().is_ok_and(|v| v == t))
    }
    pub fn forget(_: &AppHandle, what: &str) {
        if let Some(e) = entry(what) {
            let _ = e.delete_credential();
        }
    }
}
/// For tests only: files in the folder of the trial, so that no trial reaches the user's keychain.
#[cfg(feature = "drive")]
mod keychain {
    use super::{AppHandle, AppState, Manager};
    use keyring as _;

    fn file(app: &AppHandle, what: &str) -> std::path::PathBuf {
        app.state::<AppState>().own.join(format!("trial-{what}"))
    }
    pub fn read(app: &AppHandle, what: &str) -> Option<String> {
        std::fs::read_to_string(file(app, what)).ok()
    }
    pub fn write(app: &AppHandle, what: &str, t: &str) -> bool {
        std::fs::write(file(app, what), t).is_ok()
    }
    pub fn forget(app: &AppHandle, what: &str) {
        let _ = std::fs::remove_file(file(app, what));
    }
}
const SIGN_IN: &str = "google-refresh-token";
/// Kept as its code.
const KEY: &str = "sync-key";

fn key(app: &AppHandle) -> Option<Key> {
    Key::of_code(&keychain::read(app, KEY)?)
}

fn http() -> reqwest::Client {
    reqwest::Client::builder().timeout(Duration::from_secs(25)).user_agent("PerecixScripts/1").build().expect("HTTP client")
}

fn set_status(app: &AppHandle, f: impl FnOnce(&mut Status)) {
    let st = app.state::<AppState>();
    f(&mut st.sync.status.lock());
    let _ = app.emit("sync", st.sync.status());
}

/// At start.
pub fn start(app: &AppHandle) {
    let account = app.state::<AppState>().sync.scripts.account();
    let token = !account.is_empty() && keychain::read(app, SIGN_IN).is_some();
    set_status(app, |s| {
        s.available = client().is_some();
        s.signed_in = token;
        s.need_relogin = !account.is_empty() && !token;
        s.email = account;
    });
    spawn(app.clone());
}

// ---- Signing in

fn random(n: usize) -> String {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).expect("the system gives random numbers");
    URL_SAFE_NO_PAD.encode(b)
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    #[serde(default)]
    expires_in: u64,
    refresh_token: Option<String>,
    #[serde(default)]
    scope: String,
    id_token: Option<String>,
}

impl Tokens {
    /// The id_token comes directly from Google over TLS, so it is enough to read the address from it.
    fn email(&self) -> Option<String> {
        let payload = self.id_token.as_deref()?.split('.').nth(1)?;
        let v: serde_json::Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?).ok()?;
        Some(v.get("email")?.as_str()?.to_lowercase())
    }
    fn has_drive(&self) -> bool {
        self.scope.split_whitespace().any(|s| s == SCOPE_DRIVE)
    }
    fn access(&self) -> (String, Instant) {
        (self.access_token.clone(), Instant::now() + Duration::from_secs(self.expires_in.saturating_sub(60)))
    }
}

async fn authorize(app: &AppHandle, c: &Client, hint: Option<&str>) -> Result<Tokens, String> {
    let tr = |k: &str| app.state::<AppState>().tr(k);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.map_err(|e| e.to_string())?;
    let here = format!("http://127.0.0.1:{}", listener.local_addr().map_err(|e| e.to_string())?.port());
    let (verifier, state, door) = (random(48), random(18), random(18));
    let mut url = url::Url::parse(&at().auth).expect("constant address");
    url.query_pairs_mut()
        .append_pair("client_id", &c.client_id)
        .append_pair("redirect_uri", &here)
        .append_pair("response_type", "code")
        .append_pair("scope", &format!("openid email {SCOPE_DRIVE}"))
        .append_pair("code_challenge", &URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())))
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &state)
        .append_pair("access_type", "offline")
        .append_pair("include_granted_scopes", "true")
        .append_pair("prompt", if hint.is_some() { "consent" } else { "consent select_account" });
    if let Some(h) = hint {
        url.query_pairs_mut().append_pair("login_hint", h);
    }
    // The Explorer opens the browser, so it does not run as administrator, but it does not take an address with `?` and `=`
    // in it. So it gets a short one, which leads on to Google.
    let door = format!("/{door}");
    crate::commands::open(&format!("{here}{door}"));
    let code = tokio::time::timeout(Duration::from_secs(300), wait_for_code(app, listener, &door, url.as_str(), &state)).await.map_err(|_| tr("e_timeout"))??;
    let form = [
        ("code", code.as_str()),
        ("client_id", c.client_id.as_str()),
        ("client_secret", c.client_secret.as_str()),
        ("redirect_uri", here.as_str()),
        ("grant_type", "authorization_code"),
        ("code_verifier", verifier.as_str()),
    ];
    let resp = http().post(at().token).form(&form).send().await.map_err(|_| tr("e_offline"))?;
    if !resp.status().is_success() {
        return Err(tr("e_login"));
    }
    resp.json().await.map_err(|_| tr("e_login"))
}

pub async fn sign_in(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    let c = client().ok_or_else(|| st.tr("e_no_client"))?;
    let mut tok = authorize(app, &c, None).await?;
    if !tok.has_drive() {
        // When the account is switched, Google sometimes gives only the identification at first: the same account is asked once more.
        let email = tok.email().unwrap_or_default();
        tok = authorize(app, &c, Some(&email)).await?;
    }
    if !tok.has_drive() {
        return Err(st.tr("e_scope"));
    }
    let (Some(email), Some(refresh)) = (tok.email(), tok.refresh_token.clone()) else { return Err(st.tr("e_login")) };
    let _gate = st.sync.gate.lock().await;
    if !keychain::write(app, SIGN_IN, &refresh) {
        return Err(st.tr("e_keystore"));
    }
    *st.sync.access.lock() = Some(tok.access());
    st.sync.scripts.use_account(&email);
    set_status(app, |s| *s = Status { available: true, signed_in: true, email, ..Status::default() });
    st.sync.changed();
    Ok(())
}

/// Signs out on this computer; the scripts stay both here and on Drive. The access is not revoked at Google, because that
/// would stop the syncing on the account's other computers too.
pub async fn sign_out(app: &AppHandle) {
    let st = app.state::<AppState>();
    let _gate = st.sync.gate.lock().await;
    keychain::forget(app, SIGN_IN);
    keychain::forget(app, KEY);
    *st.sync.access.lock() = None;
    st.sync.scripts.use_account("");
    set_status(app, |s| *s = Status { available: s.available, ..Status::default() });
}

/// The callback's parameters: (code or error), if the request is ours (the `state` is right).
fn callback(path: &str, expected_state: &str) -> Option<Result<String, String>> {
    let url = url::Url::parse(&format!("http://127.0.0.1{path}")).ok()?;
    let q = |k: &str| url.query_pairs().find(|(a, _)| a == k).map(|(_, v)| v.to_string());
    if q("state")? != expected_state {
        return None;
    }
    q("code").map(Ok).or_else(|| q("error").map(Err))
}

async fn wait_for_code(app: &AppHandle, listener: tokio::net::TcpListener, door: &str, google: &str, state: &str) -> Result<String, String> {
    let st = app.state::<AppState>();
    loop {
        let (mut sock, _) = listener.accept().await.map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 8192];
        let Ok(Ok(n)) = tokio::time::timeout(Duration::from_secs(5), sock.read(&mut buf)).await else { continue };
        let request = String::from_utf8_lossy(&buf[..n]).into_owned();
        let path = request.split_whitespace().nth(1).unwrap_or_default();
        if path == door {
            let _ = sock.write_all(format!("HTTP/1.1 302 Found\r\nLocation: {google}\r\nCache-Control: no-store\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()).await;
            continue;
        }
        let Some(result) = callback(path, state) else {
            let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
            continue;
        };
        let body = format!(
            "<!doctype html><html lang={}><meta charset=utf-8><meta name=viewport content=\"width=device-width\"><meta name=color-scheme content=\"light dark\"><title>Perecix Scripts</title>\
             <body style=\"font:17px/1.5 system-ui;max-width:34em;margin:18vh auto;padding:0 24px\"><p style=\"font-size:22px\"><b>Perecix</b> Scripts</p><p>{}</p></body></html>",
            st.lang().code(),
            st.tr(if result.is_ok() { "web_ok" } else { "web_fail" })
        );
        let _ = sock.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
        let _ = sock.shutdown().await;
        return result.map_err(|e| st.tr(if e == "access_denied" { "e_denied" } else { "e_login" }));
    }
}

// ---- Drive

/// The app's one file in the hidden folder.
struct GoogleDrive {
    http: reqwest::Client,
    token: String,
}

async fn check(r: reqwest::RequestBuilder) -> Result<reqwest::Response, Error> {
    let resp = r.send().await?;
    match resp.status().as_u16() {
        200..=299 => Ok(resp),
        code => Err(Error::Http(code)),
    }
}

fn remote_file(v: &serde_json::Value) -> RemoteFile {
    RemoteFile { id: v["id"].as_str().unwrap_or_default().into(), version: v["version"].as_str().map(String::from) }
}

impl GoogleDrive {
    async fn create(&self, body: Vec<u8>) -> Result<RemoteFile, Error> {
        let boundary = format!("perecix{}", random(12).replace(['-', '_'], "x"));
        let meta = serde_json::json!({ "name": FILE_NAME, "parents": ["appDataFolder"], "mimeType": "application/json" });
        let mut data = format!("--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{meta}\r\n--{boundary}\r\nContent-Type: application/json\r\n\r\n").into_bytes();
        data.extend(body);
        data.extend(format!("\r\n--{boundary}--\r\n").bytes());
        let r = self.http.post(at().upload).query(&[("uploadType", "multipart"), ("fields", "id,version")]);
        let resp = check(r.bearer_auth(&self.token).header("Content-Type", format!("multipart/related; boundary={boundary}")).body(data)).await?;
        Ok(remote_file(&resp.json().await?))
    }
}

impl Drive for GoogleDrive {
    type Error = Error;

    async fn list(&self) -> Result<Vec<RemoteFile>, Error> {
        let q = format!("name='{FILE_NAME}' and trashed=false");
        let r = self.http.get(at().files).query(&[("spaces", "appDataFolder"), ("orderBy", "createdTime"), ("q", &q), ("fields", "files(id,version)")]);
        let v: serde_json::Value = check(r.bearer_auth(&self.token)).await?.json().await?;
        Ok(v["files"].as_array().map(|a| a.iter().map(remote_file).collect()).unwrap_or_default())
    }

    async fn download(&self, id: &str) -> Result<Vec<u8>, Error> {
        let r = self.http.get(format!("{}/{id}", at().files)).query(&[("alt", "media")]);
        Ok(check(r.bearer_auth(&self.token)).await?.bytes().await?.to_vec())
    }

    async fn upload(&self, id: Option<&str>, body: Vec<u8>) -> Result<RemoteFile, Error> {
        let Some(id) = id else { return self.create(body).await };
        let r = self.http.patch(format!("{}/{id}", at().upload)).query(&[("uploadType", "media"), ("fields", "id,version")]);
        match check(r.bearer_auth(&self.token).header("Content-Type", "application/json").body(body.clone())).await {
            Ok(resp) => Ok(remote_file(&resp.json().await?)),
            Err(Error::Http(404)) => self.create(body).await, // deleted meanwhile
            Err(e) => Err(e),
        }
    }

    async fn delete(&self, id: &str) -> Result<(), Error> {
        check(self.http.delete(format!("{}/{id}", at().files)).bearer_auth(&self.token)).await.map(|_| ())
    }
}

async fn access_token(app: &AppHandle) -> Result<String, Error> {
    let st = app.state::<AppState>();
    if let Some((t, until)) = st.sync.access.lock().clone() {
        if Instant::now() < until {
            return Ok(t);
        }
    }
    let c = client().ok_or(Error::Auth)?;
    let rt = keychain::read(app, SIGN_IN).ok_or(Error::Auth)?;
    let form = [("client_id", c.client_id.as_str()), ("client_secret", c.client_secret.as_str()), ("refresh_token", rt.as_str()), ("grant_type", "refresh_token")];
    let resp = http().post(at().token).form(&form).send().await?;
    match resp.status().as_u16() {
        200..=299 => {}
        400 | 401 => return Err(Error::Auth),
        code => return Err(Error::Http(code)),
    }
    let tok: Tokens = resp.json().await?;
    *st.sync.access.lock() = Some(tok.access());
    Ok(tok.access_token)
}

async fn drive(app: &AppHandle) -> Result<GoogleDrive, Error> {
    Ok(GoogleDrive { http: http(), token: access_token(app).await? })
}

/// After a refusal the access is asked for once more: it may have expired early.
async fn one_round(app: &AppHandle, key: Option<&Key>) -> Round {
    let st = app.state::<AppState>();
    let once = async || st.sync.scripts.round(&drive(app).await.map_err(Failed::Drive)?, &st.engine.library, key).await;
    match once().await {
        Err(Failed::Drive(Error::Http(401))) => {
            *st.sync.access.lock() = None;
            once().await
        }
        r => r,
    }
}

/// The code for the user's other computers, or nothing if there is none yet.
pub fn code(app: &AppHandle) -> String {
    key(app).map(|k| k.code()).unwrap_or_default()
}

/// The user has typed the code that the other computer shows. It is kept only if it opens what is on Drive.
pub async fn use_code(app: &AppHandle, code: &str) -> Result<(), String> {
    let st = app.state::<AppState>();
    let k = Key::of_code(code).ok_or_else(|| st.tr("e_code_typo"))?;
    let _gate = st.sync.gate.lock().await;
    st.sync.scripts.dirty.store(true, Ordering::SeqCst);
    let r = one_round(app, Some(&k)).await;
    if matches!(r, Err(Failed::Closed)) {
        return Err(st.tr("e_code_other"));
    }
    if r.is_ok() && !keychain::write(app, KEY, &k.code()) {
        return Err(st.tr("e_keystore"));
    }
    let error = done(app, &r);
    if error.is_empty() { Ok(()) } else { Err(error) }
}

/// The code is lost: what is on Drive is deleted, and what is here goes up with a new one.
pub async fn start_again(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    let _gate = st.sync.gate.lock().await;
    let r = async { st.sync.scripts.start_again(&drive(app).await?).await }.await;
    if let Err(e) = r {
        // The access is asked for again the next time.
        *st.sync.access.lock() = None;
        return Err(st.tr(if matches!(e, Error::Offline) { "e_offline" } else { "e_google" }));
    }
    keychain::forget(app, KEY);
    st.sync.changed();
    Ok(())
}

/// One round, if the user is signed in and has chosen.
async fn round(app: &AppHandle) -> Option<Round> {
    let st = app.state::<AppState>();
    let _gate = st.sync.gate.lock().await;
    let s = st.sync.status();
    if !s.signed_in || !s.chosen {
        return None;
    }
    set_status(app, |s| s.busy = true);
    let mut r = one_round(app, key(app).as_ref()).await;
    if matches!(r, Err(Failed::NoKey)) {
        let k = Key::random();
        if keychain::write(app, KEY, &k.code()) {
            r = one_round(app, Some(&k)).await;
        }
    }
    done(app, &r);
    Some(r)
}

/// Shows what has become of a round, and gives what was wrong.
fn done(app: &AppHandle, r: &Round) -> String {
    let st = app.state::<AppState>();
    set_status(app, |s| {
        s.busy = false;
        s.error.clear();
        s.need_code = matches!(r, Err(Failed::Closed));
        match r {
            Ok(_) => s.last = scripts_core::now(),
            Err(Failed::Drive(Error::Auth)) => (s.signed_in, s.need_relogin) = (false, true),
            Err(Failed::Drive(Error::Offline)) => s.error = st.tr("e_offline"),
            Err(Failed::Drive(Error::Http(_))) => s.error = st.tr("e_google"),
            Err(Failed::Unreadable) => s.error = st.tr("e_sync_newer"),
            Err(Failed::Folder) => s.error = st.tr("e_sync_folder"),
            Err(Failed::NoKey) => s.error = st.tr("e_keystore"),
            Err(Failed::Closed) => {}
        }
    });
    if r.as_ref().is_ok_and(|o| o.here) {
        crate::hotkeys::register(app);
        let _ = app.emit("scripts", ());
    }
    st.sync.status().error
}

fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let st = app.state::<AppState>();
        let (mut burst, mut backoff, mut wait) = (BURST.len(), 0u64, 1);
        loop {
            let woken = tokio::select! {
                _ = st.sync.notify.notified() => true,
                _ = tokio::time::sleep(Duration::from_secs(wait)) => false,
            };
            if woken {
                // Quick changes one after the other go into one upload.
                tokio::time::sleep(Duration::from_millis(900)).await;
            }
            match round(&app).await {
                None => wait = IDLE,
                Some(Ok(o)) => {
                    backoff = 0;
                    burst = if o != Outcome::default() { 0 } else { (burst + 1).min(BURST.len()) };
                    wait = BURST.get(burst).copied().unwrap_or(IDLE);
                }
                Some(Err(_)) => {
                    backoff = (backoff * 2).clamp(15, 300);
                    wait = backoff;
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_desktop_clients_are_accepted() {
        assert!(parse_client(r#"{"installed":{"client_id":"x","client_secret":"y"}}"#).is_some());
        assert!(parse_client(r#"{"web":{"client_id":"x","client_secret":"y"}}"#).is_none());
    }

    #[test]
    fn callback_needs_our_state() {
        assert_eq!(callback("/?state=s&code=4%2Fab", "s"), Some(Ok("4/ab".into())));
        assert_eq!(callback("/?state=s&error=access_denied", "s"), Some(Err("access_denied".into())));
        assert_eq!(callback("/?state=other&code=x", "s"), None);
        assert_eq!(callback("/?code=x", "s"), None);
        assert_eq!(callback("/favicon.ico", "s"), None);
    }

    #[test]
    fn email_from_token() {
        let id = format!("x.{}.y", URL_SAFE_NO_PAD.encode(r#"{"email":"New@Example.com"}"#));
        let t = Tokens { access_token: "a".into(), expires_in: 1, refresh_token: None, scope: format!("openid {SCOPE_DRIVE}"), id_token: Some(id) };
        assert_eq!((t.email().as_deref(), t.has_drive()), (Some("new@example.com"), true));
    }
}
