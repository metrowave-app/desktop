//! Window preferences kept outside the web view.

use std::{fs, path::PathBuf, sync::Mutex};

use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Values {
    /// Closing the window keeps the music playing in the tray.
    pub close_to_tray: bool,
    /// New versions are downloaded and installed without asking.
    pub auto_update: bool,
}

#[allow(clippy::derivable_impls)] // Differs per system.
impl Default for Values {
    fn default() -> Self {
        // Some Linux desktops, such as plain GNOME, have no tray to restore the window from.
        Self { close_to_tray: cfg!(windows), auto_update: true }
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
        self.change(|values| values.close_to_tray = on);
    }

    pub fn auto_update(&self) -> bool {
        self.values.lock().unwrap().auto_update
    }

    pub fn set_auto_update(&self, on: bool) {
        self.change(|values| values.auto_update = on);
    }

    fn change(&self, edit: impl FnOnce(&mut Values)) {
        let mut values = self.values.lock().unwrap();
        edit(&mut values);
        if let Some(dir) = self.path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(raw) = serde_json::to_vec_pretty(&*values) {
            let _ = fs::write(&self.path, raw);
        }
    }
}
