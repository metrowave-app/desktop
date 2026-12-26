//! Saved sign-ins. A session opens the whole account, so other users of the computer may not read it.

use std::{fs, io::Write, path::PathBuf};

use serde::{de::DeserializeOwned, Serialize};

pub struct SessionFile(Option<PathBuf>);

impl SessionFile {
    /// Without a folder nothing is written.
    pub fn new(dir: Option<&PathBuf>, name: &str) -> Self {
        Self(dir.map(|dir| dir.join(name)))
    }

    pub fn load<T: DeserializeOwned>(&self) -> Option<T> {
        serde_json::from_slice(&fs::read(self.0.as_ref()?).ok()?).ok()
    }

    pub fn save<T: Serialize>(&self, value: &T) {
        let (Some(file), Ok(raw)) = (&self.0, serde_json::to_vec(value)) else { return };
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

    pub fn delete(&self) {
        if let Some(file) = &self.0 {
            let _ = fs::remove_file(file);
        }
    }
}
