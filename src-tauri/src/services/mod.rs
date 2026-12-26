//! One module per music service. Each one only reaches the hosts named in it.

pub mod addon;
pub mod discord;
pub mod images;
pub mod login;
pub mod lyrics;
pub mod session_file;
pub mod soundcloud;
pub mod spotify;
pub mod spotify_account;
pub mod youtube;
pub mod youtube_account;

use axum::{
    body::Body,
    http::{header, StatusCode},
    response::Response,
};
use serde_json::{json, Value};

use crate::server::stream;

const JSON: &str = "application/json; charset=utf-8";

/// Failures while talking to a service. They all reach the interface as "upstream".
pub type Failure = Box<dyn std::error::Error + Send + Sync>;
pub type Outcome = Result<Response, Failure>;

pub fn reply(status: StatusCode, data: &Value) -> Response {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, JSON)
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(data.to_string()))
        .unwrap()
}

pub fn error(status: StatusCode, name: &str) -> Response {
    reply(status, &json!({ "error": name }))
}

/// Hands a JSON answer on unchanged, with its status.
pub fn pass_json(response: reqwest::Response) -> Response {
    Response::builder()
        .status(response.status())
        .header(header::CONTENT_TYPE, JSON)
        .header(header::CACHE_CONTROL, "no-store")
        .body(stream(response))
        .unwrap()
}
