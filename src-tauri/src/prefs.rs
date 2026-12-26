//! Window preferences kept outside the web view.

use std::{fs, path::PathBuf, sync::Mutex};

use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Values {
    /// Closing the window keeps the music playing in the tray.
    pub close_to_tray: bool,
}

#[allow(clippy::derivable_impls)] // Differs per system.
impl Default for Values {
    fn default() -> Self {
        // Some Linux desktops, such as plain GNOME, have no tray to restore the window from.
        Self { close_to_tray: cfg!(windows) }
    }
}

pub struct Prefs {
    path: PathBuf,
    values: Mutex<Values>,
}

impl Prefs {
    pub fn load(path: PathBuf) -> Self {
        let values = fs::read(&path).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default();
        Self { path, values: Mutex::new(values) }
    }

    pub fn close_to_tray(&self) -> bool {
        self.values.lock().unwrap().close_to_tray
    }

    pub fn set_close_to_tray(&self, on: bool) {
        let mut values = self.values.lock().unwrap();
        values.close_to_tray = on;
        if let Some(dir) = self.path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(raw) = serde_json::to_vec_pretty(&*values) {
            let _ = fs::write(&self.path, raw);
        }
    }
}
