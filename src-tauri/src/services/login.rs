//! Which service the listener wants to sign in to, and what its login page is about.
//! The windows themselves are opened in `main.rs`.

use std::collections::BTreeMap;

use axum::http::{Method, StatusCode};
use serde::Deserialize;
use serde_json::json;
use url::Url;

use super::{error, reply, Outcome};
use crate::{net::on_host, server::App};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Provider {
    Spotify,
    SoundCloud,
    YouTube,
}

/// The app's current colours, so that a login window looks like the rest of it.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Theme {
    #[serde(default)]
    pub dark: bool,
    #[serde(default)]
    colors: BTreeMap<String, String>,
}

impl Theme {
    /// The values end up in a script, so only plain names and `#rrggbb` pass.
    fn checked(mut self) -> Self {
        self.colors.retain(|name, value| {
            let hex = value.strip_prefix('#').is_some_and(|v| v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit()));
            hex && name.len() < 40 && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
        });
        self
    }
    pub fn surface(&self) -> (u8, u8, u8) {
        let value = self.colors.get("surface").and_then(|v| u32::from_str_radix(&v[1..], 16).ok()).unwrap_or(0x000f_0d12);
        let [_, r, g, b] = value.to_be_bytes();
        (r, g, b)
    }
}

pub struct Request {
    pub provider: Provider,
    pub theme: Theme,
}

/// Prepares the login page: top bar, colours, and no buttons that end in an error. Google and
/// Facebook refuse to sign in inside other programs, and SoundCloud opens Apple in a second window
/// that never reports back.
pub fn page_script(provider: Provider, theme: &Theme, title: &str, close: &str) -> String {
    let options = json!({ "id": provider.id(), "title": title, "close": close, "dark": theme.dark, "colors": theme.colors });
    include_str!("login_page.js").replace("__OPTIONS__", &options.to_string())
}

impl Provider {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "spotify" => Self::Spotify,
            "soundcloud" => Self::SoundCloud,
            "youtube" => Self::YouTube,
            _ => return None,
        })
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Spotify => "spotify",
            Self::SoundCloud => "soundcloud",
            Self::YouTube => "youtube",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Spotify => "Spotify",
            Self::SoundCloud => "SoundCloud",
            Self::YouTube => "YouTube Music",
        }
    }
    pub fn login_url(self) -> Url {
        let address = match self {
            Self::Spotify => "https://accounts.spotify.com/login?continue=https%3A%2F%2Fopen.spotify.com%2F",
            Self::SoundCloud => "https://soundcloud.com/signin",
            Self::YouTube => "https://accounts.google.com/ServiceLogin?continue=https%3A%2F%2Fmusic.youtube.com%2F",
        };
        Url::parse(address).expect("valid address")
    }
    /// Page whose cookies hold the session.
    pub fn home(self) -> Url {
        let address = match self {
            Self::Spotify => "https://open.spotify.com/",
            Self::SoundCloud => "https://soundcloud.com/",
            Self::YouTube => "https://music.youtube.com/",
        };
        Url::parse(address).expect("valid address")
    }
    /// Sign-ins through these pages cannot finish in this window.
    pub fn dead_end(self, url: &Url) -> bool {
        match self {
            Self::Spotify => on_host(url, &["accounts.google.com", "facebook.com"]),
            Self::SoundCloud => on_host(url, &["accounts.google.com", "facebook.com", "appleid.apple.com"]),
            Self::YouTube => false,
        }
    }
    /// The session from the page's cookies, once the listener has signed in.
    pub fn session(self, cookies: &[(String, String)]) -> Option<String> {
        let value = |name: &str| cookies.iter().find(|(n, v)| n == name && !v.is_empty()).map(|(_, v)| v.clone());
        match self {
            Self::Spotify => value("sp_dc"),
            Self::SoundCloud => value("oauth_token").map(|v| percent_encoding::percent_decode_str(&v).decode_utf8_lossy().trim_matches('"').to_owned()),
            Self::YouTube => ["SAPISID", "__Secure-3PAPISID", "__Secure-1PAPISID"]
                .iter()
                .any(|name| value(name).is_some())
                .then(|| cookies.iter().map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>().join("; ")),
        }
    }
}

/// POST opens the login window. GET hands the SoundCloud token to the interface, once.
pub fn call(app: &App, method: &Method, name: &str, body: &[u8]) -> Outcome {
    let Some(provider) = Provider::parse(name) else {
        return Ok(error(StatusCode::NOT_FOUND, "path"));
    };
    if method == Method::POST {
        let theme = serde_json::from_slice::<Theme>(body).unwrap_or_default().checked();
        let _ = app.logins.send(Request { provider, theme });
        return Ok(reply(StatusCode::OK, &json!({ "ok": true })));
    }
    if method == Method::GET && provider == Provider::SoundCloud {
        let token = app.soundcloud_token.lock().unwrap().take();
        return Ok(reply(StatusCode::OK, &json!({ "token": token })));
    }
    Ok(error(StatusCode::METHOD_NOT_ALLOWED, "method"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_are_found_in_cookies() {
        let jar = |list: &[(&str, &str)]| list.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect::<Vec<_>>();
        assert_eq!(Provider::Spotify.session(&jar(&[("sp_t", "x"), ("sp_dc", "S")])).as_deref(), Some("S"));
        assert_eq!(Provider::Spotify.session(&jar(&[("sp_dc", "")])), None);
        assert_eq!(Provider::SoundCloud.session(&jar(&[("oauth_token", "%222-1-2-abc%22")])).as_deref(), Some("2-1-2-abc"));
        assert_eq!(Provider::YouTube.session(&jar(&[("VISITOR", "v")])), None);
        assert_eq!(Provider::YouTube.session(&jar(&[("SID", "a"), ("SAPISID", "b")])).as_deref(), Some("SID=a; SAPISID=b"));
    }

    #[test]
    fn only_colours_reach_the_page() {
        let theme: Theme = serde_json::from_value(json!({ "dark": true, "colors": { "surface": "#102030", "x": "red;}", "Bad Name": "#000000", "y": "#12345" } })).unwrap();
        let theme = theme.checked();
        assert_eq!(theme.colors.len(), 1);
        assert_eq!(theme.surface(), (0x10, 0x20, 0x30));
        assert!(!page_script(Provider::Spotify, &theme, "T", "C").contains("__OPTIONS__"));
    }

    #[test]
    fn dead_ends_are_only_the_listed_pages() {
        let url = |a: &str| Url::parse(a).unwrap();
        assert!(Provider::Spotify.dead_end(&url("https://accounts.google.com/o/oauth2")));
        assert!(Provider::Spotify.dead_end(&url("https://www.facebook.com/login")));
        assert!(!Provider::Spotify.dead_end(&url("https://appleid.apple.com/auth")));
        assert!(!Provider::Spotify.dead_end(&url("https://www.google.com/recaptcha/api2/anchor")));
        assert!(!Provider::YouTube.dead_end(&url("https://accounts.google.com/ServiceLogin")));
    }
}
