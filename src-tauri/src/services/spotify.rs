//! Public Spotify links. Only titles are read; playback is matched on other services.

use std::sync::LazyLock;

use axum::http::StatusCode;
use regex::Regex;
use serde_json::{json, Value};
use url::Url;

use super::{error, reply, Outcome};
use crate::server::{App, Params};

static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9]{22}$").unwrap());
static DATA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?s)<script id="__NEXT_DATA__"[^>]*>(.*?)</script>"#).unwrap());

fn text<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|key| value[*key].as_str().filter(|s| !s.is_empty()))
}

fn last_url(list: &Value) -> Option<&str> {
    list.as_array()?.last()?["url"].as_str().filter(|s| !s.is_empty())
}

/// The page's own data, reduced to what the interface shows.
fn read(page: &str, kind: &str, id: &str) -> Option<Value> {
    let data: Value = serde_json::from_str(DATA.captures(page)?.get(1)?.as_str()).ok()?;
    let entity = data.pointer("/props/pageProps/state/data/entity").filter(|e| e.is_object())?;
    let name = text(entity, &["name", "title"]);
    let tracks: Vec<Value> = if kind == "track" {
        let artists: Vec<&str> = entity["artists"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str()).collect();
        vec![json!({ "title": name, "artist": artists.join(", "), "duration": entity["duration"], "id": id })]
    } else {
        let list = entity["trackList"].as_array().into_iter().flatten();
        list.map(|t| {
            let id = t["uri"].as_str().unwrap_or("").rsplit(':').next().unwrap_or("");
            json!({ "title": t["title"], "artist": t["subtitle"], "duration": t["duration"], "id": id })
        })
        .collect()
    };
    let image = last_url(&entity["coverArt"]["sources"]).or_else(|| last_url(&entity["visualIdentity"]["image"]));
    Some(json!({ "title": name.unwrap_or("Spotify"), "image": image, "tracks": tracks }))
}

pub async fn link(app: &App, params: &Params) -> Outcome {
    let (kind, id) = (params.get("type").unwrap_or(""), params.get("id").unwrap_or(""));
    if !["track", "playlist", "album"].contains(&kind) || !ID.is_match(id) {
        return Ok(error(StatusCode::BAD_REQUEST, "link"));
    }
    let response = app.net.get(&Url::parse(&format!("https://open.spotify.com/embed/{kind}/{id}"))?).send().await?;
    if !response.status().is_success() {
        return Ok(error(response.status(), "spotify"));
    }
    Ok(match read(&response.text().await?, kind, id) {
        Some(found) => reply(StatusCode::OK, &found),
        None => error(StatusCode::BAD_GATEWAY, "spotify"),
    })
}
