//! Lyrics from BetterLyrics. LrcLib is called by the interface directly.

use url::Url;

use super::{pass_json, Outcome};
use crate::server::{App, Params};

pub async fn find(app: &App, params: &Params) -> Outcome {
    let mut target = Url::parse("https://lyrics-api.boidu.dev/getLyrics")?;
    for key in ["s", "a", "d", "al"] {
        if let Some(value) = params.get(key).filter(|v| !v.is_empty()) {
            target.query_pairs_mut().append_pair(key, value);
        }
    }
    Ok(pass_json(app.net.get_plain(&target).header("accept", "application/json").send().await?))
}
