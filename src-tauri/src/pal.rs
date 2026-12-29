//! What Pal Engine relies on (integrations/pal-engine/README.md): `--serve` starts the gateway on a free port,
//! prints one "ready" line and ends with Pal Engine.

use std::sync::Arc;

use serde_json::json;

use crate::server::{router, AppState};
use crate::store::Store;
use crate::usage::Usage;
use crate::{info, lifecycle, warn};

const TOKEN_ENV: &str = "PAL_ENGINE_SESSION_TOKEN";
const PROTOCOL: u32 = 1;

fn parent_pid(args: &[String]) -> u32 {
    let at = args.iter().position(|a| a == "--parent-pid");
    at.and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(0)
}

async fn serve(state: Arc<AppState>, stop: impl std::future::Future<Output = ()> + Send + 'static) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    {
        use std::io::Write;
        let line = json!({"event": "ready", "port": port, "version": env!("CARGO_PKG_VERSION"), "protocol": PROTOCOL});
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
    info!("Listening on 127.0.0.1:{port}");
    axum::serve(listener, router(state)).with_graceful_shutdown(stop).await
}

/// The exit code.
pub fn run(args: &[String], open: impl FnOnce() -> (Store, Usage)) -> i32 {
    let token = std::env::var(TOKEN_ENV).unwrap_or_default();
    std::env::remove_var(TOKEN_ENV);
    if token.chars().count() < 32 {
        eprintln!("error: {TOKEN_ENV} is missing or too short");
        return 2;
    }
    let Ok(runtime) = tokio::runtime::Builder::new_multi_thread().enable_all().build() else {
        eprintln!("error: could not start the server runtime");
        return 1;
    };
    let parent = parent_pid(args);
    runtime.block_on(async move {
        let (stop_tx, mut stop_rx) = tokio::sync::mpsc::unbounded_channel();
        lifecycle::watch_stdin(stop_tx.clone());
        if parent != 0 && !lifecycle::watch_parent(parent, stop_tx.clone()) {
            warn!("Parent process {parent} is not running");
            return 0;
        }
        let (store, usage) = open();
        store.refresh();
        let usage = Arc::new(usage);
        let state = match AppState::new(Arc::new(store), Some(usage.clone()), token, true) {
            Ok(state) => state,
            Err(error) => {
                warn!("{error}");
                return 2;
            }
        };
        tokio::spawn(crate::prices::keep_fresh(state.store.clone()));
        let stop = async move {
            if let Some(reason) = stop_rx.recv().await {
                info!("Stopping: {reason}");
            }
        };
        let result = serve(state, stop).await;
        usage.flush();
        match result {
            Ok(()) => 0,
            Err(error) => {
                warn!("Server stopped: {}", error.kind());
                1
            }
        }
    })
}
