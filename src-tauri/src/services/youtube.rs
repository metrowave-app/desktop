//! YouTube Music catalogue. Playback uses YouTube's official embedded player in the interface.

use std::sync::LazyLock;

use axum::http::{Method, StatusCode};
use regex::Regex;
use serde_json::{json, Value};
use time::{Duration, OffsetDateTime};
use url::Url;

use super::{error, pass_json, Outcome};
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
    let version = client_version();
    body.insert(
        "context".into(),
        json!({ "client": { "clientName": "WEB_REMIX", "clientVersion": version, "hl": language, "gl": country }, "user": {} }),
    );
    let mut target = Url::parse(&format!("https://music.youtube.com/youtubei/v1/{endpoint}"))?;
    target.query_pairs_mut().append_pair("prettyPrint", "false");
    for key in ["ctoken", "continuation", "type"] {
        if let Some(value) = params.get(key) {
            target.query_pairs_mut().append_pair(key, value);
        }
    }
    let response = app
        .net
        .request(Method::POST, &target)
        .header("content-type", "application/json")
        .header("origin", "https://music.youtube.com")
        .header("referer", "https://music.youtube.com/")
        .header("x-youtube-client-name", "67")
        .header("x-youtube-client-version", version)
        .body(Value::Object(body).to_string())
        .send()
        .await?;
    Ok(pass_json(response))
}
