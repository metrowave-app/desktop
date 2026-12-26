//! SoundCloud: catalogue, streams and the optional account.

use std::sync::LazyLock;

use axum::http::{HeaderMap, Method, StatusCode};
use regex::Regex;
use reqwest::header::LOCATION;
use serde_json::json;
use tokio::sync::Mutex;
use url::Url;

use super::{error, pass_json, reply, Failure, Outcome};
use crate::{
    net::{https_url, on_host, Net},
    server::{App, Params},
};

const API: &str = "https://api-v2.soundcloud.com";
const ACCOUNT_API: &str = "https://api.soundcloud.com";
const REFERER: &str = "https://soundcloud.com/";

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("valid pattern")
}

static PATHS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"^(?:resolve|mixed-selections|me|tracks",
        r"|search(?:/(?:tracks|users|albums|playlists|queries))?",
        r"|tracks/[0-9]+/(?:related|comments)",
        r"|users/[0-9]+/(?:tracks|albums|playlists|playlists/liked_and_owned|track_likes|followings)",
        r"|playlists/[0-9]+",
        r"|media/[A-Za-z0-9:%_/\-]+)$"
    ))
});
static TOKEN: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z0-9._~+/=-]{16,4096}$"));
static SCRIPT: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"<script\b[^>]*?\bsrc\s*=\s*["'](https://a-v2\.sndcdn\.com/assets/[^"']+\.js)["']"#));
static CLIENT_ID: LazyLock<Regex> = LazyLock::new(|| pattern(r#"\bclient_id["']?\s*:\s*["']([a-zA-Z0-9]{32})["']"#));

/// Identifier of SoundCloud's web player, found once and kept until the service rejects it.
#[derive(Default)]
pub struct Session(Mutex<Option<String>>);

impl Session {
    /// `rejected` is the identifier that just failed. It is only looked up again if no other request replaced it yet.
    async fn client_id(&self, net: &Net, rejected: Option<&str>) -> Result<String, Failure> {
        let mut known = self.0.lock().await;
        if let Some(id) = known.as_ref().filter(|id| Some(id.as_str()) != rejected) {
            return Ok(id.clone());
        }
        *known = None;
        let id = find_client_id(net).await?;
        *known = Some(id.clone());
        Ok(id)
    }
}

async fn find_client_id(net: &Net) -> Result<String, Failure> {
    let home = net.get(&Url::parse(REFERER)?).send().await?.error_for_status()?.text().await?;
    let mut scripts: Vec<&str> = Vec::new();
    for found in SCRIPT.captures_iter(&home) {
        let address = found.get(1).unwrap().as_str();
        if !scripts.contains(&address) {
            scripts.push(address);
        }
    }
    for address in scripts.into_iter().rev() {
        let response = net.get(&Url::parse(address)?).send().await?;
        if !response.status().is_success() {
            continue;
        }
        if let Some(key) = CLIENT_ID.captures(&response.text().await?) {
            return Ok(key[1].to_owned());
        }
    }
    Err("SoundCloud web client identifier unavailable".into())
}

fn token(headers: &HeaderMap) -> Option<&str> {
    headers.get("x-sc-token")?.to_str().ok().filter(|t| TOKEN.is_match(t))
}

pub async fn read(app: &App, method: &Method, headers: &HeaderMap, path: &str, params: &Params) -> Outcome {
    if method != Method::GET {
        return Ok(error(StatusCode::METHOD_NOT_ALLOWED, "method"));
    }
    if !PATHS.is_match(path) {
        return Ok(error(StatusCode::NOT_FOUND, "path"));
    }
    let mut rejected: Option<String> = None;
    loop {
        let id = app.soundcloud.client_id(&app.net, rejected.as_deref()).await?;
        let mut target = Url::parse(&format!("{API}/{path}"))?;
        {
            let mut query = target.query_pairs_mut();
            for (key, value) in params.0.iter().filter(|(k, _)| k != "client_id" && k != "oauth_token") {
                query.append_pair(key, value);
            }
            query.append_pair("client_id", &id);
        }
        let mut request = app.net.get(&target).header("accept", "application/json").header("referer", REFERER);
        if let Some(token) = token(headers) {
            request = request.header("authorization", format!("OAuth {token}"));
        }
        let response = request.send().await?;
        if response.status() == StatusCode::UNAUTHORIZED && rejected.is_none() {
            rejected = Some(id);
            continue;
        }
        return Ok(pass_json(response));
    }
}

pub enum Kind {
    Like,
    Follow,
}

pub async fn write(app: &App, method: &Method, headers: &HeaderMap, kind: Kind, id: &str) -> Outcome {
    let Some(token) = token(headers).filter(|_| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())) else {
        return Ok(error(StatusCode::UNAUTHORIZED, "token"));
    };
    if method != Method::POST && method != Method::DELETE {
        return Ok(error(StatusCode::METHOD_NOT_ALLOWED, "method"));
    }
    let target = match kind {
        Kind::Like => format!("{ACCOUNT_API}/likes/tracks/soundcloud:tracks:{id}"),
        Kind::Follow => format!("{API}/me/followings/{id}?client_id={}", app.soundcloud.client_id(&app.net, None).await?),
    };
    let response = app
        .net
        .request(method.clone(), &Url::parse(&target)?)
        .header("authorization", format!("OAuth {token}"))
        .header("accept", "application/json")
        .header("referer", REFERER)
        // Without a body some servers insist on an explicit length.
        .header("content-length", "0")
        .send()
        .await?;
    let ok = response.status().is_success();
    Ok(reply(if ok { StatusCode::OK } else { response.status() }, &json!({ "ok": ok })))
}

/// Turns an `on.soundcloud.com` share link into the page it points to.
pub async fn expand(app: &App, params: &Params) -> Outcome {
    let missing = || Ok(error(StatusCode::NOT_FOUND, "link"));
    let Some(mut current) = params.get("url").and_then(https_url) else { return missing() };
    for _ in 0..4 {
        if current.host_str() != Some("on.soundcloud.com") {
            break;
        }
        let response = app.net.get_direct(&current).send().await?;
        let next = response.headers().get(LOCATION).and_then(|v| v.to_str().ok()).and_then(|v| current.join(v).ok());
        match next.and_then(|url| https_url(url.as_str())) {
            Some(url) => current = url,
            None => return missing(),
        }
    }
    if !on_host(&current, &["soundcloud.com"]) {
        return missing();
    }
    Ok(reply(StatusCode::OK, &json!({ "url": format!("https://soundcloud.com{}", current.path()) })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_paths_are_relayed() {
        for good in ["resolve", "search/tracks", "tracks/12/related", "users/9/playlists/liked_and_owned", "media/soundcloud:tracks:1/ab-c/stream/hls", "me"] {
            assert!(PATHS.is_match(good), "{good}");
        }
        for bad in ["", "me/activities", "tracks/x/related", "resolve/", "search/tracks\n", "media/../me", "users/1", "playlists/1/x"] {
            assert!(!PATHS.is_match(bad), "{bad}");
        }
    }
}
