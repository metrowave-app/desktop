//! The interface files, compiled into the program.

use axum::{
    body::Body,
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    response::Response,
};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "../ui"]
struct Ui;

fn tag(hash: [u8; 32]) -> String {
    let hex: String = hash[..12].iter().map(|b| format!("{b:02x}")).collect();
    format!("\"{hex}\"")
}

pub fn serve(method: &Method, path: &str, headers: &HeaderMap) -> Response {
    let mut response = respond(method, path, headers);
    let out = response.headers_mut();
    out.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    out.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    // The YouTube player needs to see which site embeds it.
    out.insert(header::REFERRER_POLICY, HeaderValue::from_static("strict-origin-when-cross-origin"));
    response
}

fn respond(method: &Method, path: &str, headers: &HeaderMap) -> Response {
    let status = |code| Response::builder().status(code).body(Body::empty()).unwrap();
    if method != Method::GET && method != Method::HEAD {
        return status(StatusCode::METHOD_NOT_ALLOWED);
    }
    let name = match path.trim_start_matches('/') {
        "" => "index.html",
        name => name,
    };
    let Some(file) = Ui::get(name) else {
        return status(StatusCode::NOT_FOUND);
    };
    let etag = tag(file.metadata.sha256_hash());
    if headers.get(header::IF_NONE_MATCH).is_some_and(|v| v.as_bytes() == etag.as_bytes()) {
        return status(StatusCode::NOT_MODIFIED);
    }
    let mime = match name.rsplit('.').next() {
        Some("md") => "text/plain; charset=utf-8".to_owned(),
        _ => {
            let guess = mime_guess::from_path(name).first_or_octet_stream();
            match guess.type_().as_str() {
                "text" => format!("{guess}; charset=utf-8"),
                _ => guess.to_string(),
            }
        }
    };
    Response::builder()
        .header(header::CONTENT_TYPE, mime)
        // Always revalidated, so an updated program never shows the previous interface.
        .header(header::CACHE_CONTROL, "no-cache")
        .header(header::ETAG, etag)
        .body(Body::from(file.data))
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interface_shows_the_program_version() {
        let config = Ui::get("js/config.js").unwrap();
        let text = std::str::from_utf8(&config.data).unwrap();
        assert!(text.contains(&format!("VERSION = '{}'", env!("CARGO_PKG_VERSION"))));
    }
}
