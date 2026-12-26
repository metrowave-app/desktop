//! The listener's YouTube Music account. The session is only added to catalogue pages (home,
//! library, playlists). Searches stay anonymous, so they never end up in the account's history.

use std::sync::LazyLock;

use axum::http::{Method, StatusCode};
use regex::Regex;
use reqwest::{header::SET_COOKIE, RequestBuilder, Response};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use time::OffsetDateTime;
use tokio::sync::Mutex;
use url::Url;

use super::{error, reply, session_file::SessionFile, youtube, Failure, Outcome};
use crate::{net::Net, server::App};

const ORIGIN: &str = "https://music.youtube.com";
/// Google renews some cookies with every answer. They are written to disk only now and then.
const SAVE_EVERY: i64 = 600;

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Session {
    cookies: Vec<(String, String)>,
    visitor: String,
    index: String,
    /// Set when a brand channel is selected.
    channel: Option<String>,
    name: Option<String>,
    avatar: Option<String>,
}

fn config(page: &str, key: &str) -> Option<String> {
    let found = Regex::new(&format!(r#""{key}"\s*:\s*(?:"((?:[^"\\]|\\.)*)"|([0-9]+))"#)).ok()?.captures(page)?;
    match (found.get(1), found.get(2)) {
        (Some(text), _) => serde_json::from_str::<String>(&format!("\"{}\"", text.as_str())).ok().filter(|s| !s.is_empty()),
        (_, Some(number)) => Some(number.as_str().to_owned()),
        _ => None,
    }
}

impl Session {
    fn cookie(&self, name: &str) -> Option<&str> {
        self.cookies.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
    fn cookie_header(&self) -> String {
        self.cookies.iter().map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>().join("; ")
    }
    /// Proof that the page asking also holds the account's cookie, as YouTube's own page sends it.
    fn authorization(&self, at: i64) -> Option<String> {
        let kinds = [("SAPISIDHASH", "SAPISID"), ("SAPISID1PHASH", "__Secure-1PAPISID"), ("SAPISID3PHASH", "__Secure-3PAPISID")];
        let parts: Vec<String> = kinds
            .iter()
            .filter_map(|(kind, name)| {
                let hash = Sha1::digest(format!("{at} {} {ORIGIN}", self.cookie(name)?));
                let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
                Some(format!("{kind} {at}_{hex}"))
            })
            .collect();
        (!parts.is_empty()).then(|| parts.join(" "))
    }
    pub fn sign(&self, request: RequestBuilder) -> RequestBuilder {
        let mut request = request.header("cookie", self.cookie_header()).header("x-goog-authuser", &self.index).header("x-origin", ORIGIN);
        if !self.visitor.is_empty() {
            request = request.header("x-goog-visitor-id", &self.visitor);
        }
        match self.authorization(OffsetDateTime::now_utc().unix_timestamp()) {
            Some(proof) => request.header("authorization", proof),
            None => request,
        }
    }
    pub fn user(&self) -> Value {
        self.channel.as_ref().map_or_else(|| json!({}), |id| json!({ "onBehalfOfUser": id }))
    }
    /// Takes over renewed values of cookies it already has. Reports whether anything changed.
    fn renew(&mut self, response: &Response) -> bool {
        let mut changed = false;
        for raw in response.headers().get_all(SET_COOKIE).iter().filter_map(|v| v.to_str().ok()) {
            let Some((name, value)) = raw.split(';').next().and_then(|pair| pair.split_once('=')) else { continue };
            if let Some(known) = self.cookies.iter_mut().find(|(n, _)| n == name.trim()) {
                if !value.is_empty() && value != "EXPIRED" && known.1 != value {
                    value.clone_into(&mut known.1);
                    changed = true;
                }
            }
        }
        changed
    }
}

fn find<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => map.get(key).or_else(|| map.values().find_map(|v| find(v, key))),
        Value::Array(list) => list.iter().find_map(|v| find(v, key)),
        _ => None,
    }
}

pub struct Account {
    file: SessionFile,
    state: Mutex<(Option<Session>, i64)>,
}

static WANTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[!-~]+$").unwrap());

impl Account {
    pub fn load(file: SessionFile) -> Self {
        let saved = file.load();
        Self { file, state: Mutex::new((saved, 0)) }
    }

    pub async fn session(&self) -> Option<Session> {
        self.state.lock().await.0.clone()
    }

    pub async fn disconnect(&self) {
        self.state.lock().await.0 = None;
        self.file.delete();
    }

    /// Keeps cookies that YouTube renewed in its answer.
    pub async fn remember(&self, response: &Response) {
        let mut state = self.state.lock().await;
        let (Some(session), saved_at) = &mut *state else { return };
        let now = OffsetDateTime::now_utc().unix_timestamp();
        if session.renew(response) && now - *saved_at > SAVE_EVERY {
            *saved_at = now;
            self.file.save(session);
        }
    }

    /// Checks the cookies from the login window and keeps them if they belong to an account.
    pub async fn connect(&self, app: &App, cookies: &str) -> Result<(), Failure> {
        let cookies = cookies.split("; ").filter_map(|c| c.split_once('=')).filter(|(n, v)| WANTED.is_match(n) && WANTED.is_match(v));
        let mut session = Session { cookies: cookies.map(|(n, v)| (n.to_owned(), v.to_owned())).collect(), index: "0".into(), ..Session::default() };
        let page = home_page(&app.net, &session).await?;
        session.visitor = config(&page, "VISITOR_DATA").unwrap_or_default();
        session.index = config(&page, "SESSION_INDEX").unwrap_or_else(|| "0".into());
        session.channel = config(&page, "DELEGATED_SESSION_ID");
        let menu: Value = youtube::send(app, "account/account_menu", &[], serde_json::Map::new(), Some(&session)).await?.error_for_status()?.json().await?;
        let header = find(&menu, "activeAccountHeaderRenderer").ok_or("not signed in")?;
        session.name = header["accountName"]["runs"][0]["text"].as_str().or_else(|| header["accountName"]["simpleText"].as_str()).map(str::to_owned);
        session.avatar = header["accountPhoto"]["thumbnails"].as_array().and_then(|t| t.last()).and_then(|t| t["url"].as_str()).map(str::to_owned);
        self.file.save(&session);
        *self.state.lock().await = (Some(session), OffsetDateTime::now_utc().unix_timestamp());
        Ok(())
    }
}

async fn home_page(net: &Net, session: &Session) -> Result<String, Failure> {
    let request = net.get(&Url::parse(&format!("{ORIGIN}/"))?).header("cookie", session.cookie_header());
    Ok(request.send().await?.error_for_status()?.text().await?)
}

pub async fn call(app: &App, method: &Method, route: &str) -> Outcome {
    match (method.as_str(), route) {
        ("GET", "status") => {
            let session = app.youtube.session().await;
            Ok(reply(StatusCode::OK, &json!({ "connected": session.is_some(), "name": session.as_ref().and_then(|s| s.name.as_ref()), "avatar": session.as_ref().and_then(|s| s.avatar.as_ref()) })))
        }
        ("POST", "logout") => {
            app.youtube.disconnect().await;
            Ok(reply(StatusCode::OK, &json!({ "ok": true })))
        }
        _ => Ok(error(StatusCode::NOT_FOUND, "path")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_settings_are_read() {
        let page = r#"ytcfg.set({"VISITOR_DATA":"Cgt\u003d\u003d","SESSION_INDEX":"1","DELEGATED_SESSION_ID":"123","EMPTY":"","N":2});"#;
        assert_eq!(config(page, "VISITOR_DATA").as_deref(), Some("Cgt=="));
        assert_eq!(config(page, "SESSION_INDEX").as_deref(), Some("1"));
        assert_eq!(config(page, "N").as_deref(), Some("2"));
        assert_eq!(config(page, "EMPTY"), None);
        assert_eq!(config(page, "MISSING"), None);
    }

    #[test]
    fn requests_are_signed_like_youtubes_page() {
        let session = Session { cookies: vec![("SAPISID".into(), "abc/def".into())], ..Session::default() };
        assert_eq!(session.authorization(1_700_000_000).unwrap(), "SAPISIDHASH 1700000000_523b01f033dd8ed738175261f406736fe239c73d");
        assert_eq!(Session::default().authorization(1), None);
    }
}
