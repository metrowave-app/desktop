//! Artwork and audio that the web view cannot load directly.

use std::sync::LazyLock;

use axum::{
    body::Body,
    http::{header, HeaderMap, StatusCode},
    response::Response,
};
use regex::{Captures, Regex};
use url::Url;

use super::{error, Outcome};
use crate::{
    net::{https_url, on_host},
    server::{stream, App, Params},
};

const IMAGE_HOSTS: [&str; 6] = ["sndcdn.com", "ytimg.com", "googleusercontent.com", "ggpht.com", "scdn.co", "spotifycdn.com"];
const MEDIA_HOSTS: [&str; 2] = ["sndcdn.com", "soundcloud.cloud"];
const PLAYLIST_LIMIT: u64 = 2_097_152;
static ATTRIBUTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"URI="([^"]+)""#).unwrap());
static IMAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^image/").unwrap());
static MEDIA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(audio|video|application|binary|text/plain)").unwrap());

pub async fn image(app: &App, headers: &HeaderMap, params: &Params) -> Outcome {
    relay(app, headers, params, &IMAGE_HOSTS, 604_800, &IMAGE).await
}

pub async fn media(app: &App, headers: &HeaderMap, params: &Params) -> Outcome {
    relay(app, headers, params, &MEDIA_HOSTS, 0, &MEDIA).await
}

/// The player would look for relative parts of a playlist on this server, so they get their full address.
fn absolute(playlist: &str, base: &Url) -> String {
    let full = |part: &str| base.join(part).map_or_else(|_| part.to_owned(), String::from);
    let lines = playlist.lines().map(|line| {
        if line.starts_with('#') {
            ATTRIBUTE.replace_all(line, |found: &Captures| format!("URI=\"{}\"", full(&found[1]))).into_owned()
        } else if line.trim().is_empty() {
            String::new()
        } else {
            full(line.trim())
        }
    });
    lines.collect::<Vec<_>>().join("\n")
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
    let is_playlist = kind.to_ascii_lowercase().contains("mpegurl") || target.path().ends_with(".m3u8");
    if is_playlist && upstream.status().is_success() && upstream.content_length().is_none_or(|size| size < PLAYLIST_LIMIT) {
        let body = absolute(&upstream.text().await?, &target);
        return Ok(Response::builder()
            .header(header::CONTENT_TYPE, "application/vnd.apple.mpegurl")
            .header(header::CACHE_CONTROL, "no-store")
            .body(Body::from(body))?);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlist_parts_get_full_addresses() {
        let base = Url::parse("https://playback.media-streaming.soundcloud.cloud/x/aac/playlist.m3u8?expires=1").unwrap();
        let list = "#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4?a=1\"\n#EXTINF:9.9,\ndata0.m4s?s=1\nhttps://cf.sndcdn.com/b.ts\n";
        assert_eq!(
            absolute(list, &base),
            "#EXTM3U\n#EXT-X-MAP:URI=\"https://playback.media-streaming.soundcloud.cloud/x/aac/init.mp4?a=1\"\n#EXTINF:9.9,\nhttps://playback.media-streaming.soundcloud.cloud/x/aac/data0.m4s?s=1\nhttps://cf.sndcdn.com/b.ts"
        );
    }
}
