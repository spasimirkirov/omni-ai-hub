//! New versions of the app itself: looked for once a day in the releases on GitHub, installed only when
//! the user says so. A file is installed only when it carries our signature, for the version that was
//! announced (`requireSignedVersion`), so neither GitHub nor the network can hand out another one.
//! The signatures are made in .github/workflows/release.yml, the list by scripts/latest-json.mjs.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

use crate::store::Store;
use crate::{info, warn};

const RELEASES: &str = "https://github.com/spasimirkirov/omni-ai-hub/releases";
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Default)]
pub struct Updates {
    found: Mutex<Option<Update>>,
    installing: AtomicBool,
}

#[derive(Serialize)]
pub struct View {
    version: String,
    page: String,
    /// False for a copy that was not installed (built from source, a loose .exe): it is downloaded by hand.
    installs: bool,
}

impl Updates {
    pub fn view(&self) -> Option<View> {
        let found = self.found.lock().unwrap();
        let installs = tauri::utils::platform::bundle_type().is_some();
        found.as_ref().map(|u| View { version: u.version.clone(), page: page(&u.version), installs })
    }
}

/// The page that says what is new in a version.
pub fn page(version: &str) -> String {
    let plain = !version.is_empty() && version.chars().all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c));
    if plain { format!("{RELEASES}/tag/v{version}") } else { RELEASES.into() }
}

pub fn problem(error: &Error) -> String {
    match error {
        Error::ReleaseNotFound => "There is no published version to compare with yet.".into(),
        Error::Reqwest(_) => "GitHub could not be reached. Check your internet and try again.".into(),
        Error::Network(_) => "The new version could not be downloaded. Try again later.".into(),
        Error::TargetNotFound(_) | Error::TargetsNotFound(_) => "The new version has no file for this kind of computer.".into(),
        Error::Minisign(_) | Error::Base64(_) | Error::SignatureUtf8(_) | Error::MissingSignedVersion | Error::SignedVersionMismatch { .. } => {
            "The downloaded file does not carry our signature, so it was not installed.".into()
        }
        other => format!("The update did not work: {other}"),
    }
}

/// Looks now. True when there is a newer version.
pub async fn look(app: &AppHandle, updates: &Updates) -> Result<bool, String> {
    // "/R" starts the new version after the installation. The plugin would add this run's arguments, and one
    // that began with "--hidden" would seem to have vanished.
    let builder = app.updater_builder().timeout(Duration::from_secs(30)).restart_after_install(false).installer_arg("/R");
    let updater = builder.build().map_err(|e| problem(&e))?;
    let found = updater.check().await.map_err(|e| problem(&e))?;
    let newer = found.is_some();
    *updates.found.lock().unwrap() = found;
    let _ = app.emit("update", ());
    Ok(newer)
}

/// Looks once a day, for as long as the program runs and Settings allows it.
pub async fn keep_looking(app: AppHandle, store: std::sync::Arc<Store>) {
    let mut last: Option<std::time::Instant> = None;
    // The program starts first.
    tokio::time::sleep(Duration::from_secs(8)).await;
    loop {
        if store.config().settings.look_for_updates && last.is_none_or(|at| at.elapsed() >= DAY) {
            last = Some(std::time::Instant::now());
            match look(&app, &app.state::<crate::hub::Hub>().updates).await {
                Ok(true) => info!("There is a newer version"),
                Ok(false) => {}
                Err(problem) => warn!("Looking for a newer version: {problem}"),
            }
        }
        tokio::time::sleep(Duration::from_secs(60 * 60)).await;
    }
}

/// Downloads, checks and installs the version that was found. When it works the app ends here, and the
/// new one opens its window.
pub async fn install(app: &AppHandle, updates: &Updates, progress: impl Fn(u64, u64), before: impl FnOnce()) -> Result<(), String> {
    let update = updates.found.lock().unwrap().clone().ok_or("There is no new version")?;
    if updates.installing.swap(true, Ordering::SeqCst) {
        return Err("The update is already on its way.".into());
    }
    let result = run(app, update, progress, before).await;
    updates.installing.store(false, Ordering::SeqCst);
    result.map_err(|e| problem(&e))
}

async fn run(app: &AppHandle, update: Update, progress: impl Fn(u64, u64), before: impl FnOnce()) -> Result<(), Error> {
    let mut done = 0;
    let bytes = update.download(|chunk, total| { done += chunk as u64; progress(done, total.unwrap_or(0)) }, || {}).await?;
    before();
    // Off the async threads: on Linux it may wait for the user's password.
    let result = tauri::async_runtime::spawn_blocking(move || update.install(bytes)).await;
    result.map_err(|e| Error::Io(std::io::Error::other(e)))??;
    // Windows never comes here: the installer has taken over. The others start the new one themselves,
    // without "--hidden", so the user sees it.
    app.cleanup_before_exit();
    tauri_plugin_single_instance::destroy(app);
    let mut env = app.env();
    env.args_os.truncate(1);
    tauri::process::restart(&env)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn a_problem_is_said_in_plain_words() {
        assert!(problem(&Error::ReleaseNotFound).contains("no published version"));
        assert!(problem(&Error::Network("x".into())).contains("could not be downloaded"));
        assert!(problem(&Error::MissingSignedVersion).contains("not installed"));
        assert!(problem(&Error::TargetsNotFound(vec!["linux-riscv64".into()])).contains("this kind of computer"));
    }

    #[test]
    fn what_is_new_opens_the_page_of_that_version() {
        assert_eq!(page("0.7.0"), "https://github.com/spasimirkirov/omni-ai-hub/releases/tag/v0.7.0");
        assert!(page("0.7.0/../../../evil").ends_with("/releases"), "a version from the net is not put in an address unchecked");
    }

    #[test]
    fn only_a_signed_file_of_the_announced_version_is_ever_installed() {
        let config: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let updater = &config["plugins"]["updater"];
        assert_eq!(updater["requireSignedVersion"], true);
        assert!(updater["pubkey"].as_str().unwrap().len() > 100);
        for endpoint in updater["endpoints"].as_array().unwrap() {
            assert!(endpoint.as_str().unwrap().starts_with("https://github.com/spasimirkirov/omni-ai-hub/"));
        }
        assert!(updater.get("dangerousInsecureTransportProtocol").is_none());
    }
}
