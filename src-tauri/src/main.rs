// No console window next to the player on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

use metrowave_desktop::{
    net::Net,
    prefs::Prefs,
    server::{self, App, PORT},
    services::login::{self, Provider},
    update::Updater,
};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    webview::{DownloadEvent, NewWindowResponse},
    AppHandle, Manager, RunEvent, Theme, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use tokio::{net::TcpListener, sync::mpsc};

const DOCUMENTS: [&str; 3] = ["/privacy.html", "/terms.html", "/NOTICE.md"];
/// Frames of the embedded YouTube player. On Linux they pass through the same check as the window.
const FRAMES: [&str; 5] = ["youtube.com", "youtube-nocookie.com", "google.com", "doubleclick.net", "googlesyndication.com"];

/// Set when the program closes only to start again in a new version.
static RESTART: AtomicBool = AtomicBool::new(false);

struct Words {
    show: &'static str,
    toggle: &'static str,
    next: &'static str,
    previous: &'static str,
    keep: &'static str,
    quit: &'static str,
    port_busy: &'static str,
    sign_in: &'static str,
    close: &'static str,
    update: &'static str,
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
            sign_in: "Logowanie do",
            close: "Zamknij",
            update: "Uruchom ponownie i zaktualizuj do",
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
            sign_in: "Sign in to",
            close: "Close",
            update: "Restart and update to",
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

/// Opens the login page of a service whenever the interface asks for it. The password is typed on the
/// service's own page and never seen here. The window is private: closing it forgets everything.
async fn logins(app: AppHandle, service: Arc<App>, mut wanted: mpsc::UnboundedReceiver<login::Request>) {
    while let Some(login::Request { provider, theme }) = wanted.recv().await {
        if let Some(window) = app.get_webview_window(provider.id()) {
            let _ = window.set_focus();
            continue;
        }
        match login_window(&app, provider, &theme) {
            Ok(window) => {
                tauri::async_runtime::spawn(await_session(app.clone(), service.clone(), provider, window));
            }
            Err(error) => {
                eprintln!("{} window: {error}", provider.id());
                command(&app, &format!("{}-failed", provider.id()));
            }
        }
    }
}

fn login_window(app: &AppHandle, provider: Provider, theme: &login::Theme) -> tauri::Result<WebviewWindow> {
    let main = app.clone();
    let w = words();
    let (r, g, b) = theme.surface();
    let mut builder = WebviewWindowBuilder::new(app, provider.id(), WebviewUrl::External(provider.login_url()))
        .title(format!("{} {}", w.sign_in, provider.name()))
        .inner_size(480.0, 760.0)
        .min_inner_size(400.0, 560.0)
        .center()
        .decorations(false)
        .shadow(true)
        .theme(Some(if theme.dark { Theme::Dark } else { Theme::Light }))
        .background_color(tauri::window::Color(r, g, b, 255))
        .incognito(true)
        // SoundCloud's form is in a frame.
        .initialization_script_for_all_frames(login::page_script(provider, theme, &format!("{} {}", w.sign_in, provider.name()), w.close))
        .on_navigation(move |url| {
            if provider.dead_end(url) {
                command(&main, "login-dead-end");
                return false;
            }
            url.scheme() == "https" || url.scheme() == "about"
        })
        .on_new_window(|_, _| NewWindowResponse::Deny);
    if let Some(parent) = app.get_webview_window("main") {
        builder = builder.parent(&parent)?;
    }
    let main = app.clone();
    builder
        .on_page_load(move |_, page| {
            if provider == Provider::YouTube && page.url().path().contains("/rejected") {
                command(&main, "youtube-rejected");
            }
        })
        .build()
}

async fn await_session(app: AppHandle, service: Arc<App>, provider: Provider, window: WebviewWindow) {
    let home = provider.home();
    while app.get_webview_window(provider.id()).is_some() {
        tokio::time::sleep(Duration::from_millis(800)).await;
        // Google sets its cookies before YouTube has finished signing in.
        if provider == Provider::YouTube && window.url().ok().and_then(|u| u.host_str().map(str::to_owned)).as_deref() != Some("music.youtube.com") {
            continue;
        }
        let cookies: Vec<(String, String)> =
            window.cookies_for_url(home.clone()).unwrap_or_default().iter().map(|c| (c.name().to_owned(), c.value().to_owned())).collect();
        let Some(session) = provider.session(&cookies) else { continue };
        let accepted = match provider {
            Provider::Spotify => service.spotify.connect(&service.net, session).await,
            Provider::YouTube => service.youtube.connect(&service, &session).await.map_err(|e| eprintln!("youtube sign-in: {e}")).is_ok(),
            Provider::SoundCloud => {
                *service.soundcloud_token.lock().unwrap() = Some(session);
                true
            }
        };
        let _ = window.destroy();
        command(&app, &format!("{}-{}", provider.id(), if accepted { "connected" } else { "failed" }));
        return;
    }
    command(&app, "login-closed");
}

/// Passes news about updates on to the interface and the tray, and restarts when asked to.
async fn updates(app: AppHandle, service: Arc<App>) {
    let updater = &service.updater;
    loop {
        tokio::select! {
            () = updater.changed.notified() => {
                command(&app, "update");
                if let (Some(("ready", version)), Some(tray)) = (updater.news(), app.tray_by_id("main")) {
                    let handle = app.clone();
                    // Menus may only be changed on the main thread.
                    let _ = app.run_on_main_thread(move || {
                        if let Some(prefs) = handle.try_state::<Arc<Prefs>>() {
                            let _ = tray_menu(&handle, &prefs, Some(&version)).and_then(|menu| tray.set_menu(Some(menu)));
                        }
                    });
                }
            }
            () = updater.restart.notified() => restart(&app),
        }
    }
}

/// Closes the program. A waiting installer starts it again, otherwise it starts itself.
fn restart(app: &AppHandle) {
    RESTART.store(true, Ordering::Relaxed);
    let waiting = app.try_state::<Arc<App>>().is_some_and(|service| service.updater.has_installer());
    if waiting { app.exit(0) } else { app.request_restart() }
}

fn tray_menu(app: &AppHandle, prefs: &Prefs, update: Option<&str>) -> tauri::Result<Menu<tauri::Wry>> {
    let w = words();
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let menu = Menu::with_items(
        app,
        &[
            &item("show", w.show)?,
            &PredefinedMenuItem::separator(app)?,
            &item("toggle", w.toggle)?,
            &item("next", w.next)?,
            &item("previous", w.previous)?,
            &PredefinedMenuItem::separator(app)?,
            &CheckMenuItem::with_id(app, "keep", w.keep, true, prefs.close_to_tray(), None::<&str>)?,
            &item("quit", w.quit)?,
        ],
    )?;
    if let Some(version) = update {
        menu.prepend_items(&[&item("update", &format!("{} {version}", w.update))?, &PredefinedMenuItem::separator(app)?])?;
    }
    Ok(menu)
}

fn create_tray(app: &AppHandle, prefs: Arc<Prefs>) -> tauri::Result<()> {
    let menu = tray_menu(app, &prefs, None)?;
    let mut tray = TrayIconBuilder::with_id("main").tooltip("MetroWave").menu(&menu).show_menu_on_left_click(false);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.on_menu_event(move |app, event| match event.id().as_ref() {
        "show" => show(app),
        "quit" => app.exit(0),
        "keep" => prefs.set_close_to_tray(!prefs.close_to_tray()),
        "update" => restart(app),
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
        ).with_denylist(&["spotify", "soundcloud", "youtube"]).build())
        .setup(|app| {
            let handle = app.handle().clone();
            let prefs = Arc::new(Prefs::load(app.path().app_config_dir()?.join("desktop.json")));
            let updater = Updater::new(app.path().app_cache_dir()?.join("updates"), prefs.clone());
            // Left over when the computer was switched off with the program running.
            if prefs.auto_update() && updater.install_pending(true) {
                std::process::exit(0);
            }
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
            let (sender, wanted) = mpsc::unbounded_channel();
            let service = Arc::new(App::new(net, PORT, app.path().app_config_dir().ok(), sender, updater));
            tauri::async_runtime::spawn(server::run(listener, service.clone()));
            tauri::async_runtime::spawn(logins(handle.clone(), service.clone(), wanted));
            tauri::async_runtime::spawn({
                let service = service.clone();
                async move { service.updater.run(&service.net).await }
            });
            app.manage(service.clone());
            app.manage(prefs.clone());

            let tray = create_tray(&handle, prefs.clone());
            tauri::async_runtime::spawn(updates(handle.clone(), service));
            if let Err(error) = &tray {
                eprintln!("tray: {error}");
            }
            create_window(&handle)?;
            let has_tray = tray.is_ok();
            if let Some(window) = app.get_webview_window("main") {
                let target = window.clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::Destroyed = event {
                        // An open login window would otherwise keep the program running.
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
        .run(|app, event| {
            // A click on the Dock icon brings back a window closed to the menu bar.
            #[cfg(target_os = "macos")]
            if let RunEvent::Reopen { .. } = event {
                show(app);
            }
            // A waiting update is installed once the program is closed.
            if let RunEvent::Exit = event {
                if let Some(service) = app.try_state::<Arc<App>>() {
                    service.updater.install_pending(RESTART.load(Ordering::Relaxed));
                }
            }
        });
}
