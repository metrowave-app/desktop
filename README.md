# MetroWave Desktop

[MetroWave](https://github.com/metrowave-app/metrowave) for Windows, macOS and Linux, written in Rust. The interface comes from [MetroWave PWA](https://github.com/metrowave-app/PWA), and requests to music services are handled by a server built into the app. No Cloudflare or other hosting is needed.

## Installation

Builds are available in the Actions tab, in the latest completed **Build** run, and in Releases once a tag has been added.

| System | File |
| :--- | :--- |
| Windows 10 and 11 | `MetroWave_*_x64-setup.exe`, or `MetroWave-portable.exe` (no installation) |
| macOS (Intel and Apple Silicon) | `MetroWave_*_universal.dmg` |
| Debian, Ubuntu, Mint | `MetroWave_*_amd64.deb` |
| Fedora, openSUSE | `MetroWave-*.x86_64.rpm` |
| Other distributions | `MetroWave_*_amd64.AppImage` |

The installer is not signed with a certificate, so Windows may show a SmartScreen warning.

The macOS app is not notarized. If macOS blocks it on first launch, open System Settings → Privacy & Security and choose **Open Anyway**. It does not update itself yet; it only tells you about new versions.

## Desktop features

- System tray with playback controls and an option to keep playing after the window is closed
- A single top bar: settings and window buttons on one line, with dragging and double-click behaving like a regular window
- Spotify, SoundCloud and YouTube Music accounts on one screen: playlists, likes and Home. Music from Spotify plays through SoundCloud or YouTube Music
- Ready-made playlist covers
- Background updates: Settings, About
- Media keys, keyboard shortcuts and volume control
- Discord Rich Presence: Settings, Integrations, Discord
- Library transfer from the PWA: save a backup in the PWA and restore it in Settings, Storage

## Discord Rich Presence

The MetroWave preset shows `🎤 Listening to: title - artist` and `🔑 On: source`, in the app's language. Both lines update live. Presets are in `ui/js/discord.js`; the application ID, artwork and buttons are in `src-tauri/src/services/discord.rs`. Custom presets support the `{title}`, `{artist}`, `{album}` and `{source}` fields.

## Building

Requires Rust 1.92 or newer and Node.js. On Debian and Ubuntu, also install:

```bash
sudo apt install build-essential libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev patchelf
```

```bash
npx @tauri-apps/cli@2 build
```

Output goes to `src-tauri/target/release/bundle`. To run the parity test against the original `_worker.js`:

```bash
cd src-tauri
METROWAVE_WORKER=/path/to/PWA/_worker.js cargo test
```

### New release

Change the version in `src-tauri/Cargo.toml` and `ui/js/config.js`, then push a tag such as `v1.0.1`. GitHub Actions builds the packages and adds them to Releases.

### How updates work

The app checks the latest release in Releases 20 seconds after startup and then every 6 hours. It downloads the file matching your installation type and uses it only if its SHA-256 matches the one reported by GitHub. The Windows installer runs silently after the app is closed, while the portable and AppImage versions replace their own file. `.deb` and `.rpm` packages are managed by the system, so the app only notifies you about a new version.

Pre-releases are not offered. Do not rename the files in a release, because the app identifies them by name.

## Structure

| Path | Role |
| :--- | :--- |
| `ui/` | interface embedded in the app |
| `src-tauri/src/main.rs` | window, tray, file saving |
| `src-tauri/src/server.rs` | local server on `127.0.0.1:41837`, accessible only to the app window |
| `src-tauri/src/update.rs` | updates |
| `src-tauri/src/services/` | SoundCloud, YouTube Music, accounts and sign-in, lyrics, add-ons, Discord |
| `ui/js/titlebar.js` | title bar |
| `tools/make-covers.mjs` | draws the playlist covers in `ui/covers/playlists` |

Signing in opens the service's real page in a private window. The `services/login_page.js` script hides sign-in methods that don't work there, and also applies the app's colors to these pages and adds a bar showing the real address. Spotify and YouTube Music sessions are stored in `spotify.json` and `youtube.json` in the app's config folder, outside the interface. The Spotify web player data (version, query hashes) are constants in `services/spotify_account.rs` and may need updating together with the Kotlin version.

Do not change the port: the library and settings are tied to this address.

## License

[MIT](LICENSE). Parts ported from MetroWave and Metrolist remain under GPL-3.0, so distribute the program as a whole under GPL-3.0. See [NOTICE.md](NOTICE.md) for details.
