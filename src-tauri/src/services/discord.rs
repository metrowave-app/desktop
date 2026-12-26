//! Discord Rich Presence. Talks to the Discord program on this computer, nothing is sent elsewhere.
//! What is shown (the preset and the current song) comes from the interface, see `ui/js/discord.js`.

use std::{
    sync::{
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

use axum::http::{Method, StatusCode};
use discord_rich_presence::{
    activity::{Activity, ActivityType, Assets, Button, Timestamps},
    DiscordIpc, DiscordIpcClient,
};
use serde::Deserialize;
use serde_json::json;

use super::{error, reply, Outcome};
use crate::net::https_url;

/// Application from discord.com/developers. Its picture must be uploaded there with the name in `LOGO`.
const APP_ID: &str = "1586492320054771895";
const LOGO: &str = "logo";
const BUTTONS: [(&str, &str, &str); 2] = [
    ("Zainstaluj MetroWave", "Install MetroWave", "https://github.com/metrowave-app"),
    ("Strona MetroWave", "MetroWave website", "https://metrowave.enlvis.xyz"),
];
/// Discord accepts five changes in twenty seconds.
const PAUSE: Duration = Duration::from_secs(4);
const RETRY: Duration = Duration::from_secs(15);

#[derive(Clone, Deserialize, PartialEq, Debug)]
pub struct Presence {
    details: String,
    state: String,
    #[serde(default)]
    listening: bool,
    #[serde(default)]
    polish: bool,
    cover: Option<String>,
    start: Option<i64>,
    end: Option<i64>,
}

/// Discord takes texts of 2 to 128 characters.
fn fit(text: &str) -> Option<String> {
    let text = text.trim();
    match text.chars().count() {
        0 => None,
        1 => Some(format!("{text}\u{200b}")),
        2..=128 => Some(text.to_owned()),
        _ => Some(text.chars().take(127).chain(['…']).collect()),
    }
}

impl Presence {
    fn activity(&self) -> Activity<'_> {
        let mut assets = Assets::new();
        assets = match self.cover.as_deref().filter(|c| c.len() <= 256 && https_url(c).is_some()) {
            Some(cover) => assets.large_image(cover).small_image(LOGO).small_text("MetroWave"),
            None => assets.large_image(LOGO).large_text("MetroWave"),
        };
        let buttons = BUTTONS.iter().map(|(pl, en, url)| Button::new(if self.polish { *pl } else { *en }, *url)).collect();
        let mut activity = Activity::new()
            .activity_type(if self.listening { ActivityType::Listening } else { ActivityType::Playing })
            .assets(assets)
            .buttons(buttons);
        if let Some(text) = fit(&self.details) {
            activity = activity.details(text);
        }
        if let Some(text) = fit(&self.state) {
            activity = activity.state(text);
        }
        if let Some(start) = self.start {
            let mut times = Timestamps::new().start(start);
            if let Some(end) = self.end.filter(|end| *end > start) {
                times = times.end(end);
            }
            activity = activity.timestamps(times);
        }
        activity
    }
}

type Status = Arc<Mutex<&'static str>>;

pub struct Discord {
    changes: Mutex<Sender<Option<Presence>>>,
    status: Status,
}

impl Default for Discord {
    fn default() -> Self {
        let (changes, inbox) = mpsc::channel();
        let status = Status::new(Mutex::new("off"));
        let shared = status.clone();
        thread::spawn(move || work(&inbox, &shared));
        Self { changes: Mutex::new(changes), status }
    }
}

fn update(connection: &mut Option<DiscordIpcClient>, wanted: Option<&Presence>) -> &'static str {
    let Some(presence) = wanted else {
        // Leaving also removes the presence, and frees Discord's connection.
        if let Some(mut old) = connection.take() {
            let _ = old.clear_activity();
            let _ = old.close();
        }
        return "off";
    };
    if connection.is_none() {
        let mut client = DiscordIpcClient::new(APP_ID);
        if client.connect().is_err() {
            return "waiting";
        }
        *connection = Some(client);
    }
    let client = connection.as_mut().expect("connected above");
    // Each answer is read, otherwise the pipe would fill up after a while.
    match client.set_activity(presence.activity()).and_then(|()| client.recv()) {
        Ok((_, answer)) if answer["evt"] == "ERROR" => "rejected",
        Ok(_) => "connected",
        Err(_) => {
            *connection = None;
            "waiting"
        }
    }
}

fn work(inbox: &Receiver<Option<Presence>>, status: &Status) {
    let mut connection = None;
    let mut wanted: Option<Presence> = None;
    loop {
        let waiting = *status.lock().unwrap() == "waiting";
        let first = if waiting { inbox.recv_timeout(RETRY) } else { inbox.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        match first {
            Ok(next) => wanted = next,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // Skipping quickly through songs only shows the last one.
        while let Ok(next) = inbox.try_recv() {
            wanted = next;
        }
        let now = update(&mut connection, wanted.as_ref());
        *status.lock().unwrap() = now;
        if now == "connected" {
            thread::sleep(PAUSE);
        }
    }
}

impl Discord {
    /// GET tells the current status. POST replaces what is shown, `null` removes it.
    pub fn call(&self, method: &Method, body: &[u8]) -> Outcome {
        if method == Method::POST {
            let Ok(presence) = serde_json::from_slice::<Option<Presence>>(body) else {
                return Ok(error(StatusCode::BAD_REQUEST, "body"));
            };
            let _ = self.changes.lock().unwrap().send(presence);
        } else if method != Method::GET {
            return Ok(error(StatusCode::METHOD_NOT_ALLOWED, "method"));
        }
        let status = *self.status.lock().unwrap();
        Ok(reply(StatusCode::OK, &json!({ "status": status })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_fit_discord_limits() {
        assert_eq!(fit("  "), None);
        assert_eq!(fit("a").unwrap().chars().count(), 2);
        assert_eq!(fit(&"ż".repeat(300)).unwrap().chars().count(), 128);
    }

    #[test]
    fn preset_becomes_the_expected_activity() {
        let presence: Presence = serde_json::from_value(json!({
            "polish": true, "details": "🎤 Słucha: A - B", "state": "🔑 Na: SoundCloud", "start": 10, "end": 20
        }))
        .unwrap();
        let sent = serde_json::to_value(presence.activity()).unwrap();
        assert_eq!(sent["type"], 0);
        assert_eq!(sent["details"], "🎤 Słucha: A - B");
        assert_eq!(sent["state"], "🔑 Na: SoundCloud");
        assert_eq!(sent["assets"]["large_image"], "logo");
        assert_eq!(sent["buttons"][0], json!({ "label": "Zainstaluj MetroWave", "url": "https://github.com/metrowave-app" }));
        assert_eq!(sent["buttons"][1]["url"], "https://metrowave.enlvis.xyz");
        assert_eq!(sent["timestamps"], json!({ "start": 10, "end": 20 }));
    }
}
