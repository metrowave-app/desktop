// No console window next to the player on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{path::PathBuf, sync::Arc, time::Duration};

use metrowave_desktop::{
    net::Net,
    prefs::Prefs,
    server::{self, App, PORT},
    services::spotify_account::{COOKIE, HOME, LOGIN_URL},
};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    webview::{DownloadEvent, NewWindowResponse},
    AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tokio::net::TcpListener;

const DOCUMENTS: [&str; 3] = ["/privacy.html", "/terms.html", "/NOTICE.md"];
/// Frames of the embedded YouTube player. On Linux they pass through the same check as the window.
const FRAMES: [&str; 5] = ["youtube.com", "youtube-nocookie.com", "google.com", "doubleclick.net", "googlesyndication.com"];

struct Words {
    show: &'static str,
    toggle: &'static str,
    next: &'static str,
    previous: &'static str,
    keep: &'static str,
    quit: &'static str,
    port_busy: &'static str,
    spotify: &'static str,
}

fn words() -> Words {
    if sys_locale::get_locale().is_some_and(|l| l.to_lowercase().starts_with("pl")) {
        Words {
            show: "Pokaż MetroWave",
            toggle: "Odtwórz / wstrzymaj",
            next: "Następny",
            previous: "Poprzedni",
            keep: "Zamykaj okno do zasobnika",
            quit: "Zakończ",
            port_busy: "MetroWave nie może się uruchomić, bo inny program zajmuje port 41837. Zamknij go i spróbuj ponownie.",
            spotify: "Zaloguj się do Spotify",
        }
    } else {
        Words {
            show: "Show MetroWave",
            toggle: "Play / pause",
            next: "Next",
            previous: "Previous",
            keep: "Close window to tray",
            quit: "Quit",
            port_busy: "MetroWave cannot start because another program is using port 41837. Close it and try again.",
            spotify: "Sign in to Spotify",
        }
    }
}

fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn command(app: &AppHandle, name: &str) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.eval(format!("window.metrowaveCommand?.('{name}')"));
    }
}

fn external(url: &Url) {
    if matches!(url.scheme(), "https" | "http" | "mailto") {
        let _ = open::that_detached(url.as_str());
    }
}

/// Decides whether the window itself may open an address. Everything else goes to the browser.
fn may_navigate(url: &Url) -> bool {
    if matches!(url.scheme(), "about" | "blob" | "data") {
        return true;
    }
    let own = url.host_str() == Some("127.0.0.1") && url.port() == Some(PORT);
    if own && !DOCUMENTS.contains(&url.path()) {
        return true;
    }
    if !own && url.scheme() == "https" && metrowave_desktop::net::on_host(url, &FRAMES) {
        return true;
    }
    external(url);
    false
}

/// Path that does not overwrite an existing file.
fn free_path(dir: PathBuf, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    let dot = if extension.is_empty() { "" } else { "." };
    (2..).map(|n| dir.join(format!("{stem} ({n}){dot}{extension}"))).find(|p| !p.exists()).unwrap()
}

fn create_window(app: &AppHandle) -> tauri::Result<()> {
    let address = Url::parse(&format!("http://127.0.0.1:{PORT}/")).expect("valid address");
    let downloads = app.path().download_dir().ok();
    WebviewWindowBuilder::new(app, "main", WebviewUrl::External(address))
        .title("MetroWave")
        .inner_size(1180.0, 780.0)
        .min_inner_size(420.0, 560.0)
        // The interface draws the title bar itself, see ui/js/titlebar.js.
        .decorations(false)
        .shadow(true)
        .background_color(tauri::window::Color(15, 13, 18, 255))
        .disable_drag_drop_handler()
        .on_navigation(may_navigate)
        .on_new_window(|url, _| {
            external(&url);
            NewWindowResponse::Deny
        })
        .on_document_title_changed(|window, title| {
            let _ = window.set_title(&title);
            if let Some(tray) = window.app_handle().tray_by_id("main") {
                let _ = tray.set_tooltip(Some(title));
            }
        })
        .on_download(move |webview, event| {
            match event {
                DownloadEvent::Requested { destination, .. } => {
                    let name = destination.file_name().map(|n| n.to_string_lossy().into_owned());
                    if let (Some(dir), Some(name)) = (downloads.clone(), name) {
                        *destination = free_path(dir, &name);
                    }
                }
                DownloadEvent::Finished { success, .. } => {
                    let _ = webview.eval(format!("window.metrowaveCommand?.('{}')", if success { "saved" } else { "save-failed" }));
                }
                _ => {}
            }
            true
        })
        .build()?;
    Ok(())
}

/// Opens Spotify's own login page whenever the interface asks for it. The password is typed there
/// and never seen here. The window is private: closing it forgets everything but the session.
async fn spotify_logins(app: AppHandle, service: Arc<App>) {
    loop {
        service.spotify_login.notified().await;
        let main = app.clone();
        let window = WebviewWindowBuilder::new(&app, "spotify", WebviewUrl::External(Url::parse(LOGIN_URL).expect("valid address")))
            .title(words().spotify)
            .inner_size(520.0, 760.0)
            .center()
            .incognito(true)
            .on_navigation(move |url| {
                if url.host_str() == Some("accounts.google.com") {
                    // Google refuses to sign in inside other programs.
                    command(&main, "spotify-google");
                    return false;
                }
                url.scheme() == "https" || url.scheme() == "about"
            })
            .on_new_window(|_, _| NewWindowResponse::Deny)
            .build();
        let window = match window {
            Ok(window) => window,
            Err(error) => {
                eprintln!("spotify window: {error}");
                command(&app, "spotify-failed");
                continue;
            }
        };
        let home = Url::parse(HOME).expect("valid address");
        while app.get_webview_window("spotify").is_some() {
            tokio::select! {
                () = tokio::time::sleep(Duration::from_millis(800)) => {}
                () = service.spotify_login.notified() => {
                    let _ = window.set_focus();
                }
            }
            let cookies = window.cookies_for_url(home.clone()).unwrap_or_default();
            let Some(session) = cookies.iter().find(|c| c.name() == COOKIE && !c.value().is_empty()) else { continue };
            let accepted = service.spotify.connect(&service.net, session.value().to_owned()).await;
            let _ = window.destroy();
            command(&app, if accepted { "spotify-connected" } else { "spotify-failed" });
            break;
        }
    }
}

fn create_tray(app: &AppHandle, prefs: Arc<Prefs>) -> tauri::Result<()> {
    let w = words();
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let keep = CheckMenuItem::with_id(app, "keep", w.keep, true, prefs.close_to_tray(), None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &item("show", w.show)?,
            &PredefinedMenuItem::separator(app)?,
            &item("toggle", w.toggle)?,
            &item("next", w.next)?,
            &item("previous", w.previous)?,
            &PredefinedMenuItem::separator(app)?,
            &keep,
            &item("quit", w.quit)?,
        ],
    )?;
    let mut tray = TrayIconBuilder::with_id("main").tooltip("MetroWave").menu(&menu).show_menu_on_left_click(false);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.on_menu_event(move |app, event| match event.id().as_ref() {
        "show" => show(app),
        "quit" => app.exit(0),
        "keep" => prefs.set_close_to_tray(keep.is_checked().unwrap_or(false)),
        name @ ("toggle" | "next" | "previous") => command(app, name),
        _ => {}
    })
    .on_tray_icon_event(|tray, event| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
            show(tray.app_handle());
        }
    })
    .build(app)?;
    Ok(())
}

fn main() {
    #[cfg(target_os = "linux")]
    if std::path::Path::new("/proc/driver/nvidia/version").exists() && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        // WebKitGTK shows an empty window with NVIDIA's own driver otherwise.
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .plugin(tauri_plugin_window_state::Builder::default().with_state_flags(
            tauri_plugin_window_state::StateFlags::SIZE
                | tauri_plugin_window_state::StateFlags::POSITION
                | tauri_plugin_window_state::StateFlags::MAXIMIZED,
        ).with_denylist(&["spotify"]).build())
        .setup(|app| {
            let handle = app.handle().clone();
            let listener = match tauri::async_runtime::block_on(TcpListener::bind(("127.0.0.1", PORT))) {
                Ok(listener) => listener,
                Err(error) => {
                    eprintln!("127.0.0.1:{PORT}: {error}");
                    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("MetroWave").set_description(words().port_busy).show();
                    std::process::exit(1);
                }
            };
            #[cfg(not(debug_assertions))]
            let net = Net::new()?;
            // Development builds can talk to a stand-in for the music services.
            #[cfg(debug_assertions)]
            let net = std::env::var("METROWAVE_MIRROR").map_or_else(|_| Net::new(), |base| Net::mirrored(&base))?;
            let service = Arc::new(App::new(net, PORT, app.path().app_config_dir().ok()));
            tauri::async_runtime::spawn(server::run(listener, service.clone()));
            tauri::async_runtime::spawn(spotify_logins(handle.clone(), service));

            let prefs = Arc::new(Prefs::load(app.path().app_config_dir()?.join("desktop.json")));
            let tray = create_tray(&handle, prefs.clone());
            if let Err(error) = &tray {
                eprintln!("tray: {error}");
            }
            create_window(&handle)?;
            let has_tray = tray.is_ok();
            if let Some(window) = app.get_webview_window("main") {
                let target = window.clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::Destroyed = event {
                        // An open Spotify login would otherwise keep the program running.
                        target.app_handle().exit(0);
                    }
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        if has_tray && prefs.close_to_tray() {
                            api.prevent_close();
                            let _ = target.hide();
                        }
                    }
                });
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("MetroWave could not start")
        .run(|_, _| {});
}
