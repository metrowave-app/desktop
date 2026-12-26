//! Artwork and audio that the web view cannot load directly.

use std::sync::LazyLock;

use axum::{
    http::{header, HeaderMap, StatusCode},
    response::Response,
};
use regex::Regex;

use super::{error, Outcome};
use crate::{
    net::{https_url, on_host},
    server::{stream, App, Params},
};

const IMAGE_HOSTS: [&str; 6] = ["sndcdn.com", "ytimg.com", "googleusercontent.com", "ggpht.com", "scdn.co", "spotifycdn.com"];
const MEDIA_HOSTS: [&str; 2] = ["sndcdn.com", "soundcloud.cloud"];
static IMAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^image/").unwrap());
static MEDIA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(audio|video|application|binary|text/plain)").unwrap());

pub async fn image(app: &App, headers: &HeaderMap, params: &Params) -> Outcome {
    relay(app, headers, params, &IMAGE_HOSTS, 604_800, &IMAGE).await
}

pub async fn media(app: &App, headers: &HeaderMap, params: &Params) -> Outcome {
    relay(app, headers, params, &MEDIA_HOSTS, 0, &MEDIA).await
}

async fn relay(app: &App, headers: &HeaderMap, params: &Params, hosts: &[&str], max_age: u32, types: &Regex) -> Outcome {
    let Some(target) = params.get("u").and_then(https_url).filter(|url| on_host(url, hosts)) else {
        return Ok(error(StatusCode::BAD_REQUEST, "host"));
    };
    let mut request = app.net.get(&target);
    if let Some(range) = headers.get(header::RANGE) {
        request = request.header(header::RANGE, range);
    }
    let upstream = request.send().await?;
    let kind = upstream.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("application/octet-stream").to_owned();
    if !types.is_match(&kind) {
        return Ok(error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "type"));
    }
    let mut out = Response::builder()
        .status(upstream.status())
        .header(header::CONTENT_TYPE, kind)
        .header(header::CACHE_CONTROL, format!("private, max-age={max_age}"));
    for key in [header::CONTENT_LENGTH, header::CONTENT_RANGE, header::ACCEPT_RANGES] {
        if let Some(value) = upstream.headers().get(&key) {
            out = out.header(key, value);
        }
    }
    Ok(out.body(stream(upstream))?)
}
