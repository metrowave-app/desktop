//! The listener's Spotify account: playlists, liked songs, top tracks and search. Port of the
//! Kotlin app's `spotlib`. Spotify is only asked for titles, the music is matched on other services.

use std::{
    fs,
    io::Write,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use axum::http::{Method, StatusCode};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha1::Sha1;
use tokio::sync::Mutex;
use url::Url;

use super::{error, reply, Failure, Outcome};
use crate::{
    net::Net,
    server::{App, Params},
};

pub const LOGIN_URL: &str = "https://accounts.spotify.com/login?continue=https%3A%2F%2Fopen.spotify.com%2F";
pub const HOME: &str = "https://open.spotify.com/";
pub const COOKIE: &str = "sp_dc";

// Values of Spotify's web player, the same as in the Kotlin app.
const UA: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:153.0) Gecko/20100101 Firefox/153.0";
const APP_VERSION: &str = "1.2.96.390.gd46a85db";
const CLIENT_ID: &str = "d8a5ed958d274c2e8ee717e6a4b0971d";
const TOTP_SECRET: &str = ",7/*F(\"rLJ2oxaKL^f+E1xvP@N";
const TOTP_VERSION: u32 = 61;
const QUERY_URL: &str = "https://api-partner.spotify.com/pathfinder/v2/query";
const LIBRARY: (&str, &str) = ("libraryV3", "390c78e5b951029bad359785e69b07b536a509c581cbcd0aded5e5067f187455");
const PLAYLIST: (&str, &str) = ("fetchPlaylistContents", "e4b2953f160e58e38ac025d79b5a9b3aceee5c4c716598e9830bfceb69faff5f");
const LIKED: (&str, &str) = ("fetchLibraryTracks", "087278b20b743578a6262c2b0b4bcd20d879c503cc359a2285baf083ef944240");
const PROFILE: (&str, &str) = ("profileAttributes", "08ffb4730af3746e04a8301396f20875dbbce10c75243803091a9274eacc8ac0");
const SEARCH: (&str, &str) = ("searchDesktop", "4801118d4a100f756e833d33984436a3899cff359c532f8fd3aaf174b60b3b49");
const PAGE: u64 = 50;
const SEARCH_PAGE: u64 = 12;
/// Spotify does not say how long a client token lasts, so it is renewed every hour.
const CLIENT_TOKEN_MS: u64 = 3_600_000;

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn one_time_code(at_ms: u64) -> String {
    let key: String = TOTP_SECRET.bytes().enumerate().map(|(i, c)| (usize::from(c) ^ (i % 33 + 9)).to_string()).collect();
    let mut mac = Hmac::<Sha1>::new_from_slice(key.as_bytes()).expect("any length is fine");
    mac.update(&(at_ms / 1000 / 30).to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let offset = usize::from(digest[19] & 0x0f);
    let number = u32::from_be_bytes([digest[offset] & 0x7f, digest[offset + 1], digest[offset + 2], digest[offset + 3]]);
    format!("{:06}", number % 1_000_000)
}

#[derive(Debug)]
enum Problem {
    /// Spotify no longer accepts the saved session.
    SignedOut,
    Other(Failure),
}
impl<E: Into<Failure>> From<E> for Problem {
    fn from(e: E) -> Self {
        Self::Other(e.into())
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
struct Saved {
    session: String,
    name: Option<String>,
    avatar: Option<String>,
}

#[derive(Default)]
struct State {
    saved: Option<Saved>,
    access: Option<(String, u64)>,
    client: Option<(String, u64)>,
}

pub struct Account {
    file: Option<PathBuf>,
    state: Mutex<State>,
}

impl Account {
    pub fn load(file: Option<PathBuf>) -> Self {
        let saved = file.as_ref().and_then(|f| fs::read(f).ok()).and_then(|raw| serde_json::from_slice(&raw).ok());
        Self { file, state: Mutex::new(State { saved, ..State::default() }) }
    }

    /// The session opens the whole account, so other users of the computer may not read the file.
    fn store(&self, saved: Option<&Saved>) {
        let Some(file) = &self.file else { return };
        let Some(raw) = saved.and_then(|s| serde_json::to_vec(s).ok()) else {
            let _ = fs::remove_file(file);
            return;
        };
        if let Some(dir) = file.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        if let Ok(mut out) = options.open(file) {
            let _ = out.write_all(&raw);
        }
    }

    /// Checks a session from the login window and keeps it if Spotify accepts it.
    pub async fn connect(&self, net: &Net, session: String) -> bool {
        *self.state.lock().await = State { saved: Some(Saved { session, ..Saved::default() }), ..State::default() };
        let Ok(page) = self.query(net, PROFILE, json!({})).await else {
            self.disconnect().await;
            return false;
        };
        let profile = &page["data"]["me"]["profile"];
        let text = |key: &str| profile[key].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
        let avatar = text("avatar").or_else(|| profile["avatar"]["sources"][0]["url"].as_str().map(str::to_owned));
        let mut state = self.state.lock().await;
        if let Some(saved) = &mut state.saved {
            saved.name = text("name").or_else(|| text("username"));
            saved.avatar = avatar;
            self.store(Some(saved));
        }
        true
    }

    pub async fn disconnect(&self) {
        *self.state.lock().await = State::default();
        self.store(None);
    }

    /// Access and client token, renewed when needed.
    async fn tokens(&self, net: &Net) -> Result<(String, String), Problem> {
        let mut state = self.state.lock().await;
        let session = state.saved.as_ref().ok_or(Problem::SignedOut)?.session.clone();
        if state.access.as_ref().is_none_or(|(_, until)| *until < now_ms() + 60_000) {
            let code = one_time_code(now_ms());
            let url = format!("{HOME}api/token?reason=init&productType=web-player&totp={code}&totpServer={code}&totpVer={TOTP_VERSION}");
            let response = net
                .bare(Method::GET, &Url::parse(&url)?)
                .header("user-agent", UA)
                .header("accept", "*/*")
                .header("referer", HOME)
                .header("cookie", format!("{COOKIE}={session}"))
                .send()
                .await?;
            if matches!(response.status(), StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
                return Err(Problem::SignedOut);
            }
            let token: Value = response.error_for_status()?.json().await?;
            if token["isAnonymous"].as_bool().unwrap_or(true) {
                return Err(Problem::SignedOut);
            }
            let access = token["accessToken"].as_str().ok_or("no access token")?.to_owned();
            state.access = Some((access, token["accessTokenExpirationTimestampMs"].as_u64().unwrap_or(0)));
        }
        if state.client.as_ref().is_none_or(|(_, at)| at + CLIENT_TOKEN_MS < now_ms()) {
            let body = json!({ "client_data": { "client_version": APP_VERSION, "client_id": CLIENT_ID, "js_sdk_data": {
                "device_brand": "unknown", "device_model": "unknown", "os": "android", "os_version": "unknown", "device_id": uuid::Uuid::new_v4().to_string(), "device_type": "computer"
            } } });
            let answer: Value = net
                .bare(Method::POST, &Url::parse("https://clienttoken.spotify.com/v1/clienttoken")?)
                .header("user-agent", UA)
                .header("accept", "application/json")
                .header("content-type", "application/json")
                .header("origin", "https://open.spotify.com")
                .header("referer", HOME)
                .body(body.to_string())
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            state.client = Some((answer["granted_token"]["token"].as_str().ok_or("no client token")?.to_owned(), now_ms()));
        }
        Ok((state.access.as_ref().unwrap().0.clone(), state.client.as_ref().unwrap().0.clone()))
    }

    /// Forgets the tokens but keeps the session, for one more try with new ones.
    async fn renew(&self) {
        let mut state = self.state.lock().await;
        state.access = None;
        state.client = None;
    }

    async fn query(&self, net: &Net, (name, hash): (&str, &str), variables: Value) -> Result<Value, Problem> {
        let body = json!({ "variables": variables, "operationName": name, "extensions": { "persistedQuery": { "version": 1, "sha256Hash": hash } } }).to_string();
        for attempt in 0..3 {
            let (access, client) = self.tokens(net).await?;
            let response = net
                .bare(Method::POST, &Url::parse(QUERY_URL)?)
                .header("user-agent", UA)
                .header("accept", "application/json")
                .header("content-type", "application/json;charset=UTF-8")
                .header("origin", "https://open.spotify.com")
                .header("referer", HOME)
                .header("app-platform", "WebPlayer")
                .header("spotify-app-version", APP_VERSION)
                .header("authorization", format!("Bearer {access}"))
                .header("client-token", client)
                .body(body.clone())
                .send()
                .await?;
            match response.status() {
                StatusCode::UNAUTHORIZED if attempt == 0 => self.renew().await,
                StatusCode::UNAUTHORIZED => return Err(Problem::SignedOut),
                StatusCode::TOO_MANY_REQUESTS if attempt < 2 => {
                    let wait = response.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(2u64);
                    tokio::time::sleep(std::time::Duration::from_secs(wait.min(10))).await;
                }
                _ => {
                    let data: Value = response.error_for_status()?.json().await?;
                    return if data.get("errors").is_some() { Err("Spotify returned errors".into()) } else { Ok(data) };
                }
            }
        }
        Err("Spotify is busy".into())
    }

    /// Playlists of the account, including those inside folders.
    async fn playlists(&self, net: &Net) -> Result<Value, Problem> {
        let mut found = Vec::new();
        let mut liked = 0;
        let mut folders = vec![Value::Null];
        let mut seen = 0;
        while seen < folders.len() && seen < 100 {
            let mut offset = 0;
            loop {
                let page = self
                    .query(net, LIBRARY, json!({
                        "filters": [], "order": null, "textFilter": "", "features": ["LIKED_SONGS", "YOUR_EPISODES_V2", "PRERELEASES", "PRERELEASES_V2", "CLIPS", "EVENTS"],
                        "limit": PAGE, "offset": offset, "flatten": false, "expandedFolders": [], "folderUri": folders[seen], "includeFoldersWhenFlattening": true
                    }))
                    .await?;
                let library = &page["data"]["me"]["libraryV3"];
                for wrapper in list(&library["items"]).map(|entry| &entry["item"]) {
                    let data = &wrapper["data"];
                    let Some(uri) = data["uri"].as_str().or_else(|| wrapper["_uri"].as_str()) else { continue };
                    match wrapper["__typename"].as_str().unwrap_or("") {
                        "LibraryFolderResponseWrapper" if !folders.contains(&json!(uri)) => folders.push(json!(uri)),
                        "PlaylistResponseWrapper" => {
                            if let Some(id) = uri.strip_prefix("spotify:playlist:") {
                                found.push(json!({
                                    "id": id, "title": data["name"], "owner": data["ownerV2"]["data"]["name"],
                                    "image": data["images"]["items"][0]["sources"][0]["url"]
                                }));
                            }
                        }
                        "LibraryPseudoPlaylistResponseWrapper" if uri == "spotify:collection:tracks" => liked = data["count"].as_u64().unwrap_or(0),
                        _ => {}
                    }
                }
                offset += PAGE;
                if offset >= library["totalCount"].as_u64().unwrap_or(0) {
                    break;
                }
            }
            seen += 1;
        }
        Ok(json!({ "playlists": found, "liked": liked }))
    }

    async fn tracks(&self, net: &Net, id: &str, offset: u64) -> Result<Value, Problem> {
        let page = if id == "liked" {
            self.query(net, LIKED, json!({ "offset": offset, "limit": PAGE })).await?
        } else {
            let uri = format!("spotify:playlist:{id}");
            self.query(net, PLAYLIST, json!({ "uri": uri, "offset": offset, "limit": PAGE, "includeEpisodeContentRatingsV2": true })).await?
        };
        let content = if id == "liked" { &page["data"]["me"]["library"]["tracks"] } else { &page["data"]["playlistV2"]["content"] };
        let rows = list(&content["items"]).count() as u64;
        Ok(page_of(content, offset + rows, content["totalCount"].as_u64()))
    }

    async fn search(&self, net: &Net, text: &str, offset: u64) -> Result<Value, Problem> {
        let page = self
            .query(net, SEARCH, json!({
                "searchTerm": text, "offset": offset, "limit": SEARCH_PAGE, "numberOfTopResults": 5, "includeAudiobooks": false,
                "includeArtistHasConcertsField": false, "includePreReleases": false, "includeLocalConcertsField": false, "includeAuthors": false
            }))
            .await?;
        let search = &page["data"]["searchV2"];
        let shelf = if search["tracksV2"].is_object() { &search["tracksV2"] } else { &search["tracks"] };
        let rows = list(&shelf["items"]).count() as u64;
        Ok(page_of(shelf, offset + rows, shelf["totalCount"].as_u64()))
    }

    async fn top(&self, net: &Net) -> Result<Value, Problem> {
        let (access, _) = self.tokens(net).await?;
        let response = net
            .bare(Method::GET, &Url::parse("https://api.spotify.com/v1/me/top/tracks?limit=20&time_range=medium_term")?)
            .header("user-agent", UA)
            .header("authorization", format!("Bearer {access}"))
            .send()
            .await?;
        let data: Value = response.error_for_status()?.json().await?;
        let tracks: Vec<Value> = list(&data["items"])
            .filter_map(|t| {
                let id = t["uri"].as_str()?.strip_prefix("spotify:track:")?;
                let artists: Vec<&str> = list(&t["artists"]).filter_map(|a| a["name"].as_str()).collect();
                Some(json!({ "id": id, "title": t["name"], "artists": artists, "album": t["album"]["name"], "duration": t["duration_ms"], "explicit": t["explicit"], "image": t["album"]["images"][0]["url"] }))
            })
            .collect();
        Ok(json!({ "tracks": tracks, "next": null }))
    }
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn page_of(shelf: &Value, end: u64, total: Option<u64>) -> Value {
    let tracks: Vec<Value> = list(&shelf["items"]).filter_map(track).collect();
    let more = !list(&shelf["items"]).next().is_none() && end < total.unwrap_or(0);
    json!({ "tracks": tracks, "next": more.then_some(end), "total": total })
}

/// One song. Local files, podcasts and removed songs are left out.
fn track(entry: &Value) -> Option<Value> {
    let wrapper = ["itemV2", "track", "item"].iter().map(|k| &entry[*k]).find(|v| v.is_object()).unwrap_or(entry);
    let node = if wrapper["data"].is_object() { &wrapper["data"] } else { wrapper };
    let uri = node["uri"].as_str().or_else(|| wrapper["_uri"].as_str()).or_else(|| wrapper["uri"].as_str())?;
    let id = uri.strip_prefix("spotify:track:")?;
    let title = node["name"].as_str().filter(|n| !n.is_empty())?;
    let artists: Vec<&str> = list(&node["artists"]["items"]).filter_map(|a| a["profile"]["name"].as_str()).collect();
    let duration = [&node["duration"]["totalMilliseconds"], &node["trackDuration"]["totalMilliseconds"], &node["duration"]].into_iter().find_map(Value::as_u64);
    let album = &node["albumOfTrack"];
    Some(json!({
        "id": id, "title": title, "artists": artists, "album": album["name"], "duration": duration,
        "explicit": node["contentRating"]["label"] == "EXPLICIT", "image": album["coverArt"]["sources"][0]["url"]
    }))
}

pub async fn call(app: &App, method: &Method, route: &str, params: &Params) -> Outcome {
    let account = &app.spotify;
    let offset = params.get("offset").and_then(|v| v.parse().ok()).unwrap_or(0);
    let result = match (method.as_str(), route) {
        ("GET", "status") => {
            let saved = account.state.lock().await.saved.clone();
            return Ok(reply(StatusCode::OK, &json!({ "connected": saved.is_some(), "name": saved.as_ref().and_then(|s| s.name.as_ref()), "avatar": saved.as_ref().and_then(|s| s.avatar.as_ref()) })));
        }
        ("POST", "login") => {
            app.spotify_login.notify_one();
            return Ok(reply(StatusCode::OK, &json!({ "ok": true })));
        }
        ("POST", "logout") => {
            account.disconnect().await;
            return Ok(reply(StatusCode::OK, &json!({ "ok": true })));
        }
        ("GET", "playlists") => account.playlists(&app.net).await,
        ("GET", "top") => account.top(&app.net).await,
        ("GET", "search") => account.search(&app.net, params.get("q").unwrap_or(""), offset).await,
        ("GET", "tracks") => {
            let id = params.get("id").unwrap_or("");
            if id != "liked" && (id.len() != 22 || !id.bytes().all(|b| b.is_ascii_alphanumeric())) {
                return Ok(error(StatusCode::BAD_REQUEST, "id"));
            }
            account.tracks(&app.net, id, offset).await
        }
        _ => return Ok(error(StatusCode::NOT_FOUND, "path")),
    };
    match result {
        Ok(data) => Ok(reply(StatusCode::OK, &data)),
        Err(Problem::SignedOut) => {
            account.disconnect().await;
            Ok(error(StatusCode::UNAUTHORIZED, "login"))
        }
        Err(Problem::Other(e)) => {
            eprintln!("spotify {route}: {e}");
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_songs_are_listed() {
        let song = json!({ "itemV2": { "data": { "__typename": "Track", "uri": "spotify:track:abc", "name": "Song", "trackDuration": { "totalMilliseconds": 61000 },
            "artists": { "items": [{ "profile": { "name": "A" } }, { "profile": { "name": "B" } }] }, "contentRating": { "label": "EXPLICIT" },
            "albumOfTrack": { "name": "Album", "coverArt": { "sources": [{ "url": "https://i.scdn.co/image/1" }] } } } } });
        assert_eq!(
            track(&song).unwrap(),
            json!({ "id": "abc", "title": "Song", "artists": ["A", "B"], "album": "Album", "duration": 61000, "explicit": true, "image": "https://i.scdn.co/image/1" })
        );
        assert!(track(&json!({ "itemV2": { "data": { "uri": "spotify:local:x", "name": "File" } } })).is_none());
        assert!(track(&json!({ "itemV2": { "data": { "uri": "spotify:episode:x", "name": "Podcast" } } })).is_none());
    }

    #[test]
    fn one_time_codes_match_the_kotlin_app() {
        // Computed separately from the algorithm in Totp.kt.
        assert_eq!(one_time_code(1_798_322_000_000), "489000");
        assert_eq!(one_time_code(0), "204513");
    }
}
