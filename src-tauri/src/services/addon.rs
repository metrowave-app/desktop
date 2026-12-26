//! Add-ons live on addresses chosen by the listener. Only small JSON documents pass through.

use axum::http::StatusCode;
use futures_util::StreamExt;
use serde_json::Value;

use super::{error, reply, Outcome};
use crate::{
    net::{https_url, is_public_name},
    server::{App, Params},
};

const LIMIT: usize = 2_097_152;

pub async fn fetch(app: &App, params: &Params) -> Outcome {
    let Some(target) = params.get("u").and_then(https_url).filter(is_public_name) else {
        return Ok(error(StatusCode::BAD_REQUEST, "address"));
    };
    let response = app.net.get_addon(&target).send().await?;
    if response.content_length().is_some_and(|size| size > LIMIT as u64) {
        return Ok(error(StatusCode::PAYLOAD_TOO_LARGE, "size"));
    }
    if !response.status().is_success() {
        return Ok(error(response.status(), "addon"));
    }
    let mut raw = Vec::new();
    let mut chunks = response.bytes_stream();
    while let Some(chunk) = chunks.next().await {
        raw.extend_from_slice(&chunk?);
        if raw.len() > LIMIT {
            return Ok(error(StatusCode::PAYLOAD_TOO_LARGE, "size"));
        }
    }
    Ok(match serde_json::from_slice::<Value>(&raw) {
        Ok(data) => reply(StatusCode::OK, &data),
        Err(_) => error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "manifest"),
    })
}
