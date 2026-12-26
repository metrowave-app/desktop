//! Which service the listener wants to sign in to, and what its login page is about.
//! The windows themselves are opened in `main.rs`.

use axum::http::{Method, StatusCode};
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

/// Google and Facebook refuse to sign in inside other programs. SoundCloud also opens Apple in a
/// second window that never reports back. These buttons are hidden instead of ending in an error.
const HIDE: &str = r#"(() => {
  const HOSTS = /(^|\.)(spotify|soundcloud)\.com$/;
  if (!HOSTS.test(location.hostname)) return;
  const DEAD = /(^|\.)soundcloud\.com$/.test(location.hostname) ? /google|facebook|apple/i : /google|facebook/i;
  const style = document.createElement('style');
  style.textContent = '[data-metrowave-hidden]{display:none!important}';
  const sweep = () => {
    if (!style.isConnected) document.documentElement?.append(style);
    let hidden = false;
    for (const el of document.querySelectorAll('button, a, [role=button]')) {
      if (el.dataset.metrowaveHidden) { hidden = true; continue; }
      const text = el.textContent.trim();
      const about = [el.dataset.testid, el.getAttribute('aria-label'), el.title, el.className?.toString(), text.length < 60 ? text : ''].join(' ');
      if (DEAD.test(about)) { el.dataset.metrowaveHidden = hidden = '1'; }
    }
    if (hidden) for (const el of document.querySelectorAll('span, p, div')) if (!el.children.length && /^(or|lub|albo)$/i.test(el.textContent.trim())) el.dataset.metrowaveHidden = '1';
  };
  let due = 0;
  new MutationObserver(() => { cancelAnimationFrame(due); due = requestAnimationFrame(sweep); }).observe(document, { childList: true, subtree: true });
  addEventListener('DOMContentLoaded', sweep);
})();"#;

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
    pub fn script(self) -> &'static str {
        if self == Self::YouTube { "" } else { HIDE }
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
pub async fn call(app: &App, method: &Method, name: &str) -> Outcome {
    let Some(provider) = Provider::parse(name) else {
        return Ok(error(StatusCode::NOT_FOUND, "path"));
    };
    if method == Method::POST {
        let _ = app.logins.send(provider);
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
    fn dead_ends_are_only_the_listed_pages() {
        let url = |a: &str| Url::parse(a).unwrap();
        assert!(Provider::Spotify.dead_end(&url("https://accounts.google.com/o/oauth2")));
        assert!(Provider::Spotify.dead_end(&url("https://www.facebook.com/login")));
        assert!(!Provider::Spotify.dead_end(&url("https://appleid.apple.com/auth")));
        assert!(!Provider::Spotify.dead_end(&url("https://www.google.com/recaptcha/api2/anchor")));
        assert!(!Provider::YouTube.dead_end(&url("https://accounts.google.com/ServiceLogin")));
    }
}
