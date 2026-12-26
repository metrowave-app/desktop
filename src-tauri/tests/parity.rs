//! Sends the same requests to this server and to the original `_worker.js`, with a stand-in for
//! the music services behind both, and compares the answers and what each service was asked.
//! Needs Node.js. Run with: METROWAVE_WORKER=/path/to/PWA/_worker.js cargo test --test parity
use std::process::Command;

use metrowave_desktop::{
    net::Net,
    server::{router, App},
};
use tokio::net::TcpListener;

#[tokio::test(flavor = "multi_thread")]
async fn answers_match_the_worker() {
    let Ok(worker) = std::env::var("METROWAVE_WORKER") else {
        eprintln!("METROWAVE_WORKER is not set, skipping");
        return;
    };
    let mirror = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let prefs = std::sync::Arc::new(metrowave_desktop::prefs::Prefs::load("/nonexistent/desktop.json".into()));
    let updater = metrowave_desktop::update::Updater::new("/nonexistent".into(), prefs);
    let mut app = App::new(Net::mirrored(&format!("http://127.0.0.1:{mirror}")).unwrap(), port, None, tokio::sync::mpsc::unbounded_channel().0, updater);
    app.country = "US".into();
    tokio::spawn(async move { axum::serve(listener, router(app.into())).await });
    let status = tokio::task::spawn_blocking(move || {
        Command::new("node")
            .args(["tests/parity.mjs", &worker, &port.to_string(), &mirror.to_string()])
            .status()
            .expect("Node.js")
    })
    .await
    .unwrap();
    assert!(status.success());
}
