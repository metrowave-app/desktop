//! Updates in the background. New versions come from the project's GitHub releases. A file is only
//! used if its SHA-256 matches the one GitHub lists for it.
//!
//! - Windows, installed: the installer waits on disk and runs silently when the program closes.
//! - Windows, portable, and AppImage: the file is replaced at once and used from the next start.
//! - deb and rpm: belong to the system's package manager, so the listener is only told.

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::http::{Method, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::sync::Notify;
use url::Url;

use crate::{
    net::Net,
    prefs::Prefs,
    services::{error, reply, Failure, Outcome},
};

const LATEST: &str = "https://api.github.com/repos/metrowave-app/desktop/releases/latest";
const DOWNLOADS: &str = "https://github.com/metrowave-app/desktop/releases/download/";
pub const PAGE: &str = "https://github.com/metrowave-app/desktop/releases/latest";
const FIRST_CHECK: Duration = Duration::from_secs(20);
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const LIMIT: u64 = 400 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Installer,
    Portable,
    AppImage,
    /// Installed by a package manager, or run from the source.
    Manual,
}

impl Kind {
    fn detect() -> Self {
        if cfg!(debug_assertions) && env::var_os("METROWAVE_UPDATE_TARGET").is_none() || !cfg!(target_arch = "x86_64") {
            return Self::Manual;
        }
        if cfg!(windows) {
            let installed = env::current_exe().is_ok_and(|exe| exe.with_file_name("uninstall.exe").exists());
            return if installed { Self::Installer } else { Self::Portable };
        }
        if target().is_some() { Self::AppImage } else { Self::Manual }
    }
    fn matches(self, name: &str) -> bool {
        match self {
            Self::Installer => name.ends_with("_x64-setup.exe"),
            Self::Portable => name == "MetroWave-portable.exe",
            Self::AppImage => name.ends_with("_amd64.AppImage"),
            Self::Manual => false,
        }
    }
}

/// The file that is replaced by a portable update.
fn target() -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        return env::var_os("METROWAVE_UPDATE_TARGET").map(PathBuf::from);
    }
    if cfg!(windows) { env::current_exe().ok() } else { env::var_os("APPIMAGE").map(PathBuf::from) }
}

/// `v1.2.3` as numbers. Anything else, such as a preview, is not offered.
fn version(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.trim().trim_start_matches('v').split('.');
    let numbers = [parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?];
    parts.next().is_none().then_some(numbers)
}

fn is_newer(found: &str) -> bool {
    version(found).zip(version(env!("CARGO_PKG_VERSION"))).is_some_and(|(found, own)| found > own)
}

struct Release {
    version: String,
    /// Address, SHA-256 and file name for this kind of installation.
    file: Option<(Url, String, String)>,
}

fn read_release(data: &Value, kind: Kind) -> Option<Release> {
    let version = data["tag_name"].as_str().filter(|v| is_newer(v))?.trim_start_matches('v').to_owned();
    let file = data["assets"].as_array()?.iter().find_map(|asset| {
        let name = asset["name"].as_str().filter(|n| kind.matches(n) && !n.contains(['/', '\\']))?;
        let address = asset["browser_download_url"].as_str().filter(|a| a.starts_with(DOWNLOADS))?;
        let hash = asset["digest"].as_str()?.strip_prefix("sha256:").filter(|h| h.len() == 64)?;
        let small = asset["size"].as_u64().is_some_and(|size| size <= LIMIT);
        small.then_some((Url::parse(address).ok()?, hash.to_ascii_lowercase(), name.to_owned()))
    });
    Some(Release { version, file })
}

/// An installer that is ready to run.
#[derive(Clone, Serialize, Deserialize)]
struct Pending {
    version: String,
    file: PathBuf,
    sha256: String,
    /// A failed installation is not started again and again.
    tried: bool,
}

#[derive(Clone, Default)]
struct State {
    step: &'static str,
    version: Option<String>,
}

pub struct Updater {
    kind: Kind,
    dir: PathBuf,
    prefs: Arc<Prefs>,
    state: Mutex<State>,
    check: Notify,
    /// Asks the window code to close the program and start it again.
    pub restart: Notify,
    /// Tells the window code that something changed.
    pub changed: Notify,
}

fn hash_of(file: &Path) -> Option<String> {
    let mut hasher = Sha256::new();
    std::io::copy(&mut fs::File::open(file).ok()?, &mut hasher).ok()?;
    Some(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl Updater {
    pub fn new(dir: PathBuf, prefs: Arc<Prefs>) -> Self {
        if let Some(old) = target().map(|t| t.with_extension("old")) {
            let _ = fs::remove_file(old);
        }
        Self {
            kind: Kind::detect(),
            dir,
            prefs,
            state: Mutex::new(State { step: "idle", version: None }),
            check: Notify::new(),
            restart: Notify::new(),
            changed: Notify::new(),
        }
    }

    fn set(&self, step: &'static str, version: Option<String>) {
        *self.state.lock().unwrap() = State { step, version };
        self.changed.notify_one();
    }

    /// `ready` with the version once a restart would finish the update, `available` if it needs the listener.
    pub fn news(&self) -> Option<(&'static str, String)> {
        let state = self.state.lock().unwrap().clone();
        state.version.filter(|_| matches!(state.step, "ready" | "available")).map(|version| (state.step, version))
    }

    fn list(&self) -> PathBuf {
        self.dir.join("pending.json")
    }

    fn pending(&self) -> Option<Pending> {
        let pending: Pending = serde_json::from_slice(&fs::read(self.list()).ok()?).ok()?;
        // The hash is checked again: the file may have been lying there for days.
        let good = is_newer(&pending.version) && !pending.tried && hash_of(&pending.file).as_deref() == Some(&pending.sha256);
        good.then_some(pending)
    }

    pub fn has_installer(&self) -> bool {
        self.kind == Kind::Installer && self.pending().is_some()
    }

    /// Runs a waiting installer. It closes what is left of this program and works without windows.
    pub fn install_pending(&self, start_again: bool) -> bool {
        if self.kind != Kind::Installer || !start_again && !self.prefs.auto_update() {
            return false;
        }
        let Some(mut pending) = self.pending() else { return false };
        pending.tried = true;
        if serde_json::to_vec(&pending).ok().and_then(|raw| fs::write(self.list(), raw).ok()).is_none() {
            return false;
        }
        let mut installer = Command::new(&pending.file);
        installer.args(["/S", "/UPDATE"]);
        if start_again {
            installer.arg("/R");
        }
        installer.spawn().is_ok()
    }

    /// Checks now and then for as long as the program runs.
    pub async fn run(&self, net: &Net) {
        let mut wait = FIRST_CHECK;
        loop {
            let asked = tokio::select! {
                () = tokio::time::sleep(wait) => false,
                () = self.check.notified() => true,
            };
            wait = EVERY;
            if !asked && !self.prefs.auto_update() || self.news().is_some_and(|(step, _)| step == "ready") {
                continue;
            }
            self.set("checking", None);
            if let Err(e) = self.update(net).await {
                eprintln!("update: {e}");
                self.set("failed", None);
            }
        }
    }

    async fn update(&self, net: &Net) -> Result<(), Failure> {
        let response = net.get_plain(&Url::parse(LATEST)?).header("accept", "application/vnd.github+json").send().await?;
        if response.status() == StatusCode::NOT_FOUND {
            // Nothing has been released yet.
            self.set("current", None);
            return Ok(());
        }
        let data: Value = response.error_for_status()?.json().await?;
        let Some(release) = read_release(&data, self.kind) else {
            self.set("current", None);
            return Ok(());
        };
        let Some((address, sha256, name)) = release.file else {
            self.set("available", Some(release.version));
            return Ok(());
        };
        if self.pending().is_some_and(|p| p.version == release.version) {
            self.set("ready", Some(release.version));
            return Ok(());
        }
        self.set("downloading", Some(release.version.clone()));
        let in_place = target().filter(|_| self.kind != Kind::Installer);
        let file = match &in_place {
            // Next to the program, so that the final step is a plain rename.
            Some(target) => target.with_extension("new"),
            None => self.dir.join(name),
        };
        if let Err(e) = download(net, &address, &sha256, &file).await {
            let _ = fs::remove_file(&file);
            return Err(e);
        }
        match in_place {
            Some(target) => {
                if let Err(e) = replace(&target, &file) {
                    // For example a folder that only an administrator may change.
                    eprintln!("update: {e}");
                    let _ = fs::remove_file(&file);
                    self.set("available", Some(release.version));
                    return Ok(());
                }
            }
            None => fs::write(self.list(), serde_json::to_vec(&Pending { version: release.version.clone(), file, sha256, tried: false })?)?,
        }
        self.set("ready", Some(release.version));
        Ok(())
    }

    pub fn call(&self, method: &Method, route: &str) -> Outcome {
        match (method.as_str(), route) {
            ("GET", "status") => {}
            ("POST", "check") => {
                self.set("checking", None);
                self.check.notify_one();
            }
            ("POST", "restart") => self.restart.notify_one(),
            ("POST", "on") => {
                self.prefs.set_auto_update(true);
                self.check.notify_one();
            }
            ("POST", "off") => self.prefs.set_auto_update(false),
            _ => return Ok(error(StatusCode::NOT_FOUND, "path")),
        }
        let state = self.state.lock().unwrap().clone();
        Ok(reply(StatusCode::OK, &json!({ "step": state.step, "version": state.version, "auto": self.prefs.auto_update(), "manual": self.kind == Kind::Manual, "page": PAGE })))
    }
}

async fn download(net: &Net, address: &Url, sha256: &str, file: &Path) -> Result<(), Failure> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut response = net.get_plain(address).send().await?.error_for_status()?;
    let mut out = fs::File::create(file)?;
    let mut hasher = Sha256::new();
    let mut size = 0;
    while let Some(chunk) = response.chunk().await? {
        size += chunk.len() as u64;
        if size > LIMIT {
            return Err("the file is too large".into());
        }
        hasher.update(&chunk);
        out.write_all(&chunk)?;
    }
    out.sync_all()?;
    if hex(&hasher.finalize()) != sha256 {
        return Err("the checksum does not match".into());
    }
    Ok(())
}

/// Windows lets a running program be renamed but not overwritten, so the old file steps aside first.
fn replace(target: &Path, new: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    fs::set_permissions(new, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    if cfg!(windows) {
        let old = target.with_extension("old");
        let _ = fs::remove_file(&old);
        fs::rename(target, &old)?;
        return fs::rename(new, target).inspect_err(|_| {
            let _ = fs::rename(&old, target);
        });
    }
    fs::rename(new, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_newer_stable_versions_count() {
        assert!(is_newer("v999.0.0") && is_newer("999.0.0"));
        assert!(!is_newer(env!("CARGO_PKG_VERSION")) && !is_newer("v0.9.9"));
        assert!(!is_newer("v999.0.0-beta") && !is_newer("nightly") && !is_newer("v999.0") && !is_newer("v999.0.0.1"));
        assert!(version("1.10.0") > version("1.9.9"));
    }

    #[test]
    fn files_must_come_from_the_project_and_carry_a_checksum() {
        let good = "a".repeat(64);
        let asset = |name: &str, url: &str, digest: Value| json!({ "tag_name": "v999.0.0", "assets": [{ "name": name, "browser_download_url": url, "digest": digest, "size": 5 }] });
        let own = format!("{DOWNLOADS}v999.0.0/f");
        let file = |data: &Value, kind| read_release(data, kind).unwrap().file;
        let hash = json!(format!("sha256:{good}"));
        assert!(file(&asset("MetroWave_999.0.0_x64-setup.exe", &own, hash.clone()), Kind::Installer).is_some());
        assert!(file(&asset("MetroWave_999.0.0_x64-setup.exe", &own, hash.clone()), Kind::Portable).is_none());
        assert!(file(&asset("MetroWave-portable.exe", "https://evil.example/f", hash.clone()), Kind::Portable).is_none());
        assert!(file(&asset("MetroWave-portable.exe", &own, Value::Null), Kind::Portable).is_none());
        assert!(file(&asset("MetroWave_999.0.0_amd64.AppImage", &own, hash), Kind::Manual).is_none());
    }
}
