//! The local server behind the window. It listens on 127.0.0.1 only and answers only the
//! interface that it serves itself, so other programs' web pages cannot use it.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use axum::{
    body::{to_bytes, Body},
    extract::{Request, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::Response,
    Router,
};
use tokio::{net::TcpListener, sync::mpsc};
use url::form_urlencoded;

use crate::{
    assets,
    net::Net,
    update::Updater,
    services::{self, addon, discord::Discord, images, login, lyrics, session_file::SessionFile, soundcloud, spotify, spotify_account, youtube, youtube_account},
};

/// Saved music and settings belong to this address, so the port must never change.
pub const PORT: u16 = 41837;

pub struct App {
    pub net: Net,
    pub soundcloud: soundcloud::Session,
    pub discord: Discord,
    pub spotify: spotify_account::Account,
    pub updater: Updater,
    pub youtube: youtube_account::Account,
    /// Asks the window code to open a login page.
    pub logins: mpsc::UnboundedSender<login::Request>,
    /// Waits here after a sign-in until the interface takes it.
    pub soundcloud_token: Mutex<Option<String>>,
    /// Country used for the YouTube Music catalogue when the listener chose none.
    pub country: String,
    host: String,
}

impl App {
    /// `data` is the folder for saved sign-ins. Without it nothing is written.
    pub fn new(net: Net, port: u16, data: Option<PathBuf>, logins: mpsc::UnboundedSender<login::Request>, updater: Updater) -> Self {
        let spotify = spotify_account::Account::load(SessionFile::new(data.as_ref(), "spotify.json"));
        let youtube = youtube_account::Account::load(SessionFile::new(data.as_ref(), "youtube.json"));
        Self { net, spotify, youtube, logins, updater, soundcloud_token: Mutex::default(), soundcloud: Default::default(), discord: Default::default(), country: system_country(), host: format!("127.0.0.1:{port}") }
    }
}

fn system_country() -> String {
    let locale = sys_locale::get_locale().unwrap_or_default();
    locale
        .split(['-', '_', '.'])
        .skip(1)
        .find(|part| part.len() == 2 && part.bytes().all(|b| b.is_ascii_uppercase()))
        .unwrap_or("US")
        .to_owned()
}

/// Query parameters in the order they were sent.
pub struct Params(pub Vec<(String, String)>);

impl Params {
    fn parse(query: Option<&str>) -> Self {
        Self(form_urlencoded::parse(query.unwrap_or("").as_bytes()).into_owned().collect())
    }
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
}

fn allowed(headers: &HeaderMap, host: &str) -> bool {
    let text = |name: header::HeaderName| headers.get(name).and_then(|v| v.to_str().ok());
    // A foreign host name here means another site was pointed at this computer.
    if text(header::HOST) != Some(host) {
        return false;
    }
    if let Some(site) = headers.get("sec-fetch-site") {
        return site == "same-origin";
    }
    let own = format!("http://{host}");
    match text(header::ORIGIN).or_else(|| text(header::REFERER)) {
        Some(from) => from.strip_prefix(&own).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')),
        None => false,
    }
}

async fn handle(State(app): State<Arc<App>>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    let path = parts.uri.path();
    let Some(route) = path.strip_prefix("/api/") else {
        if parts.headers.get(header::HOST).is_none_or(|h| h.as_bytes() != app.host.as_bytes()) {
            return services::error(StatusCode::FORBIDDEN, "origin");
        }
        return assets::serve(&parts.method, path, &parts.headers);
    };
    if !allowed(&parts.headers, &app.host) {
        return services::error(StatusCode::FORBIDDEN, "origin");
    }
    let params = Params::parse(parts.uri.query());
    let (method, headers) = (&parts.method, &parts.headers);
    let result = match route.split_once('/') {
        Some(("sc-like", id)) => soundcloud::write(&app, method, headers, soundcloud::Kind::Like, id).await,
        Some(("sc-follow", id)) => soundcloud::write(&app, method, headers, soundcloud::Kind::Follow, id).await,
        Some(("sc", rest)) => soundcloud::read(&app, method, headers, rest, &params).await,
        Some(("spotify-account", rest)) => spotify_account::call(&app, method, rest, &params).await,
        Some(("update", rest)) => app.updater.call(method, rest),
        Some(("yt-account", rest)) => youtube_account::call(&app, method, rest).await,
        Some(("login", provider)) => match to_bytes(body, 1 << 14).await {
            Ok(bytes) => login::call(&app, method, provider, &bytes),
            Err(_) => Ok(services::error(StatusCode::PAYLOAD_TOO_LARGE, "size")),
        },
        Some(("yt", endpoint)) => match to_bytes(body, 1 << 20).await {
            Ok(bytes) => youtube::call(&app, method, endpoint, &params, &bytes).await,
            Err(_) => Ok(services::error(StatusCode::PAYLOAD_TOO_LARGE, "size")),
        },
        Some(_) => Ok(services::error(StatusCode::NOT_FOUND, "path")),
        None => match route {
            "discord" => match to_bytes(body, 1 << 14).await {
                Ok(bytes) => app.discord.call(method, &bytes),
                Err(_) => Ok(services::error(StatusCode::PAYLOAD_TOO_LARGE, "size")),
            },
            "sc-expand" => soundcloud::expand(&app, &params).await,
            "spotify" => spotify::link(&app, &params).await,
            "lyrics" => lyrics::find(&app, &params).await,
            "img" => images::image(&app, headers, &params).await,
            "media" => images::media(&app, headers, &params).await,
            "addon" => addon::fetch(&app, &params).await,
            _ => Ok(services::error(StatusCode::NOT_FOUND, "path")),
        },
    };
    let mut response = result.unwrap_or_else(|_| services::error(StatusCode::BAD_GATEWAY, "upstream"));
    response.headers_mut().insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    response
}

pub fn router(app: Arc<App>) -> Router {
    Router::new().fallback(handle).with_state(app)
}

pub async fn run(listener: TcpListener, app: Arc<App>) -> std::io::Result<()> {
    axum::serve(listener, router(app)).await
}

/// Body that is handed on while it arrives, so long tracks never sit in memory.
pub fn stream(response: reqwest::Response) -> Body {
    Body::from_stream(response.bytes_stream())
}
