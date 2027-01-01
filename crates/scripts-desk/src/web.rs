//! Web requests. A password from the Safe goes into them here, so the script never sees it.

use std::time::Duration;

use reqwest::blocking::Client;
use reqwest::redirect::Policy;
use scripts_core::engine::{Act, ActError};
use serde_json::{json, Value};

const MOST: usize = 20 * 1024 * 1024;

pub fn request(act: &Act, m: &Value, secret: impl FnOnce(&str) -> Result<String, ActError>) -> Result<Value, ActError> {
    let bad = |e: reqwest::Error| ActError::new(e.without_url().to_string());
    let url = reqwest::Url::parse(m["url"].as_str().unwrap_or_default()).map_err(|_| ActError::new("not a web address"))?;
    let host = url.host_str().unwrap_or_default().to_string();
    if !act.meta().may("net", &host) {
        return Err(ActError::not_allowed(&format!("net:{host}")));
    }
    let local = ["localhost", "127.0.0.1"].contains(&host.as_str());
    if url.scheme() != "https" && !(local && url.scheme() == "http") {
        return Err(ActError::new("only https addresses can be used"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(ActError::new("there can be no password in the address: use auth"));
    }
    let method = reqwest::Method::from_bytes(m["method"].as_str().unwrap_or("GET").as_bytes()).map_err(|_| ActError::new("unknown method"))?;
    let timeout = Duration::from_secs_f64(m["timeout"].as_f64().unwrap_or(30.0).clamp(1.0, 600.0));
    // Another host has not been allowed, and the password would go there too.
    let same = Policy::custom(move |a| if a.url().host_str() == Some(&host) && a.previous().len() < 10 { a.follow() } else { a.stop() });
    let client = Client::builder().timeout(timeout).redirect(same).user_agent("Perecix Scripts").build().map_err(bad)?;
    let mut r = client.request(method, url);
    for (k, v) in m["headers"].as_object().into_iter().flatten() {
        r = r.header(k, v.as_str().map(String::from).unwrap_or_else(|| v.to_string()));
    }
    if !m["json"].is_null() {
        r = r.json(&m["json"]);
    } else if let Some(b) = m["body"].as_str() {
        r = r.body(b.to_string());
    }
    let mut hidden = None;
    if let Some(entry) = m["auth"].as_str() {
        let p = secret(entry)?;
        r = match m["user"].as_str() {
            Some(u) => r.basic_auth(u, Some(&p)),
            None => {
                // A line end often gets copied with a token.
                let t = p.trim();
                if t.is_empty() || !t.bytes().all(|b| (32..127).contains(&b)) {
                    return Err(ActError::new(format!("the password of this entry can't be sent as a token, because it is empty or has other than plain characters in it: {entry}")));
                }
                r.bearer_auth(t)
            }
        };
        hidden = Some(p);
    }
    let answer = r.send().map_err(bad)?;
    let status = answer.status().as_u16();
    let bytes = answer.bytes().map_err(bad)?;
    if bytes.len() > MOST {
        return Err(ActError::new("the answer is too long"));
    }
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if let Some(p) = hidden.filter(|p| !p.is_empty()) {
        text = text.replace(&p, "•••");
        if p.trim().len() > 3 {
            text = text.replace(p.trim(), "•••");
        }
    }
    let parsed = serde_json::from_str::<Value>(&text).unwrap_or_default();
    Ok(json!({ "status": status, "text": text, "json": parsed }))
}
