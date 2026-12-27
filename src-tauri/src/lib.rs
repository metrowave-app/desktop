//! MetroWave for Windows, macOS and Linux. The interface in `ui/` is embedded in the program and talks
//! to the server in `server`, which runs inside the same process and only on this computer.

pub mod assets;
pub mod net;
pub mod prefs;
pub mod server;
pub mod services;
pub mod update;
