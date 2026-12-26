//! YouTube Music catalogue. Playback uses YouTube's official embedded player in the interface.

use std::sync::LazyLock;

use axum::http::{Method, StatusCode};
use regex::Regex;
use serde_json::{json, Map, Value};
use time::{Duration, OffsetDateTime};
use url::Url;

use super::{error, pass_json, youtube_account::Session, Failure, Outcome};
use crate::server::{App, Params};

const ENDPOINTS: [&str; 4] = ["search", "browse", "next", "music/get_search_suggestions"];
static LANGUAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z]{2}(-[A-Z]{2})?$").unwrap());
static COUNTRY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Z]{2}$").unwrap());

fn client_version() -> String {
    let day = OffsetDateTime::now_utc() - Duration::DAY;
    format!("1.{:04}{:02}{:02}.01.00", day.year(), u8::from(day.month()), day.day())
}

pub async fn call(app: &App, method: &Method, endpoint: &str, params: &Params, body: &[u8]) -> Outcome {
    if method != Method::POST || !ENDPOINTS.contains(&endpoint) {
        return Ok(error(StatusCode::NOT_FOUND, "path"));
    }
    let Ok(Value::Object(mut body)) = serde_json::from_slice(body) else {
        return Ok(error(StatusCode::BAD_REQUEST, "body"));
    };
    let mut choice = |key: &str, rule: &Regex, fallback: &str| match body.shift_remove(key) {
        Some(Value::String(value)) if rule.is_match(&value) => value,
        _ => fallback.to_owned(),
    };
    let language = choice("hl", &LANGUAGE, "en");
    let country = choice("gl", &COUNTRY, &app.country);
    body.insert("hl".into(), json!(language));
    body.insert("gl".into(), json!(country));
    let query: Vec<(&str, &str)> = ["ctoken", "continuation", "type"].into_iter().filter_map(|key| Some((key, params.get(key)?))).collect();
    // Only catalogue pages are personal. Searches never reach the account.
    let session = if endpoint == "browse" { app.youtube.session().await } else { None };
    let response = send(app, endpoint, &query, body, session.as_ref()).await?;
    if session.is_some() {
        app.youtube.remember(&response).await;
        if response.status() == StatusCode::UNAUTHORIZED {
            app.youtube.disconnect().await;
            return Ok(error(StatusCode::UNAUTHORIZED, "login"));
        }
    }
    Ok(pass_json(response))
}

/// Asks YouTube Music, for the account in `session` or anonymously.
pub async fn send(app: &App, endpoint: &str, query: &[(&str, &str)], mut body: Map<String, Value>, session: Option<&Session>) -> Result<reqwest::Response, Failure> {
    let language = body.shift_remove("hl").unwrap_or_else(|| json!("en"));
    let country = body.shift_remove("gl").unwrap_or_else(|| json!(app.country));
    let version = client_version();
    let user = session.map_or_else(|| json!({}), Session::user);
    body.insert("context".into(), json!({ "client": { "clientName": "WEB_REMIX", "clientVersion": version, "hl": language, "gl": country }, "user": user }));
    let mut target = Url::parse(&format!("https://music.youtube.com/youtubei/v1/{endpoint}"))?;
    target.query_pairs_mut().append_pair("prettyPrint", "false").extend_pairs(query);
    let mut request = app
        .net
        .request(Method::POST, &target)
        .header("content-type", "application/json")
        .header("origin", "https://music.youtube.com")
        .header("referer", "https://music.youtube.com/")
        .header("x-youtube-client-name", "67")
        .header("x-youtube-client-version", version);
    if let Some(session) = session {
        request = session.sign(request);
    }
    Ok(request.body(Value::Object(body).to_string()).send().await?)
}
