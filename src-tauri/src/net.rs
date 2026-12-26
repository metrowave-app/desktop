//! HTTP clients and the checks that decide which addresses may be contacted.

use std::{
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::Duration,
};

use reqwest::{
    dns::{Addrs, Name, Resolve, Resolving},
    redirect::Policy,
    Client, RequestBuilder,
};
use url::{Host, Url};

pub const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36";
pub const APP_UA: &str = concat!("MetroWave-Desktop/", env!("CARGO_PKG_VERSION"));

/// An `https:` address without credentials or a custom port.
pub fn https_url(value: &str) -> Option<Url> {
    let url = Url::parse(value).ok()?;
    let plain = url.scheme() == "https" && url.username().is_empty() && url.password().is_none() && url.port().is_none();
    plain.then_some(url)
}

pub fn on_host(url: &Url, hosts: &[&str]) -> bool {
    url.host_str().is_some_and(|host| {
        hosts.iter().any(|h| host == *h || host.strip_suffix(h).is_some_and(|rest| rest.ends_with('.')))
    })
}

/// Add-on addresses are typed in by the listener, so they must be public host names.
pub fn is_public_name(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => {
            let name = name.trim_end_matches('.');
            name.contains('.') && ![".local", ".internal", ".localhost", ".lan", ".home.arpa"].iter().any(|s| name.ends_with(s))
        }
        _ => false,
    }
}

fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_loopback() || v4.is_link_local() || v4.is_unspecified() || v4.is_broadcast(),
        IpAddr::V6(v6) => {
            let first = v6.segments()[0];
            v6.to_ipv4_mapped().is_some_and(|v4| is_private(v4.into()))
                || v6.is_loopback()
                || v6.is_unspecified()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80
        }
    }
}

/// Refuses names that lead to the listener's own computer or home network.
struct PublicOnly;

impl Resolve for PublicOnly {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let found: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0)).await?.filter(|a| !is_private(a.ip())).collect();
            if found.is_empty() {
                return Err("address is not public".into());
            }
            Ok(Box::new(found.into_iter()) as Addrs)
        })
    }
}

#[derive(Clone)]
pub struct Net {
    web: Client,
    direct: Client,
    addon: Client,
    /// Tests send every request to a local server instead of the real services.
    mirror: Option<Arc<str>>,
}

impl Net {
    pub fn new() -> reqwest::Result<Self> {
        Self::build(None)
    }

    pub fn mirrored(base: &str) -> reqwest::Result<Self> {
        Self::build(Some(base.into()))
    }

    fn build(mirror: Option<Arc<str>>) -> reqwest::Result<Self> {
        let base = || Client::builder().connect_timeout(Duration::from_secs(12)).read_timeout(Duration::from_secs(30));
        let addon_redirects = Policy::custom(|attempt| {
            if attempt.previous().len() > 5 {
                attempt.error("too many redirects")
            } else if https_url(attempt.url().as_str()).is_some_and(|u| is_public_name(&u)) {
                attempt.follow()
            } else {
                attempt.error("address is not public")
            }
        });
        let https_redirects = Policy::custom(|attempt| {
            if attempt.previous().len() > 5 || attempt.url().scheme() != "https" {
                attempt.error("redirect refused")
            } else {
                attempt.follow()
            }
        });
        let addon = base().redirect(addon_redirects);
        Ok(Self {
            web: base().redirect(https_redirects).build()?,
            direct: base().redirect(Policy::none()).build()?,
            addon: if mirror.is_some() { addon } else { addon.dns_resolver(Arc::new(PublicOnly)) }.build()?,
            mirror,
        })
    }

    fn target(&self, url: &Url) -> String {
        match &self.mirror {
            Some(base) => format!("{base}/{}{}{}", url.host_str().unwrap_or(""), url.path(), url.query().map(|q| format!("?{q}")).unwrap_or_default()),
            None => url.to_string(),
        }
    }

    pub fn request(&self, method: reqwest::Method, url: &Url) -> RequestBuilder {
        self.web.request(method, self.target(url)).header("user-agent", UA)
    }

    pub fn get(&self, url: &Url) -> RequestBuilder {
        self.request(reqwest::Method::GET, url)
    }

    /// Does not follow redirects, so the caller can check each step.
    pub fn get_direct(&self, url: &Url) -> RequestBuilder {
        self.direct.get(self.target(url)).header("user-agent", UA)
    }

    /// Sends exactly the headers the caller sets and follows no redirects.
    pub fn bare(&self, method: reqwest::Method, url: &Url) -> RequestBuilder {
        self.direct.request(method, self.target(url))
    }

    /// Introduces itself as MetroWave instead of a browser.
    pub fn get_plain(&self, url: &Url) -> RequestBuilder {
        self.web.get(self.target(url)).header("user-agent", APP_UA)
    }

    pub fn get_addon(&self, url: &Url) -> RequestBuilder {
        self.addon.get(self.target(url)).header("user-agent", APP_UA).header("accept", "application/json")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_match_whole_labels() {
        let hosts = ["sndcdn.com"];
        for (address, expected) in [
            ("https://sndcdn.com/a", true),
            ("https://i1.sndcdn.com/a", true),
            ("https://evilsndcdn.com/a", false),
            ("https://sndcdn.com.evil.net/a", false),
        ] {
            assert_eq!(on_host(&Url::parse(address).unwrap(), &hosts), expected, "{address}");
        }
    }

    #[test]
    fn only_plain_https_is_accepted() {
        assert!(https_url("https://example.com/x?y=1").is_some());
        for bad in ["http://example.com", "https://u:p@example.com", "https://example.com:8443", "file:///etc/passwd", "x"] {
            assert!(https_url(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn addons_cannot_reach_the_home_network() {
        for bad in ["https://192.168.0.1", "https://[::1]", "https://localhost", "https://nas.local", "https://3232235521", "https://a.internal"] {
            assert!(!is_public_name(&Url::parse(bad).unwrap()), "{bad}");
        }
        assert!(is_public_name(&Url::parse("https://addon.example.com").unwrap()));
        for ip in ["127.0.0.1", "10.0.0.2", "192.168.1.1", "169.254.1.1", "::1", "fd00::1", "fe80::1", "::ffff:10.0.0.1"] {
            assert!(is_private(ip.parse().unwrap()), "{ip}");
        }
        assert!(!is_private("1.1.1.1".parse().unwrap()));
    }
}
