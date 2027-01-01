//! The version number, and keeping the game up to date from its GitHub releases.
//!
//! A check asks GitHub for the latest release. If that's newer, this system's
//! file is downloaded and compared with the SHA-256 that GitHub lists for it.
//! Windows then swaps the .exe, and the new version runs from the next start.
//! On Android the player has to tap once to install. The parts that differ
//! between systems are in platform.rs.

use crate::platform::{self, Outcome};
use crate::save;
use sha2::{Digest, Sha256};
use std::sync::{Mutex, OnceLock};

/// Another address can be built in to try updates out: see docs/DEVELOPING.md.
const LATEST: &str = match option_env!("MOBE_UPDATE_URL") {
    Some(url) => url,
    None => "https://api.github.com/repos/MoBeReal/mobe-bubble-shooter/releases/latest",
};
/// Where to get the game by hand, if it can't update itself.
pub const DOWNLOAD_PAGE: &str = "https://github.com/MoBeReal/mobe-bubble-shooter/releases/latest";
/// How a release's file for this system ends.
const FILE_ENDING: &str = if cfg!(target_os = "android") { "-android.apk" } else { "-windows-x64.exe" };
/// Seconds between automatic checks while the game stays open.
const CHECK_EVERY: f64 = 6.0 * 3600.0;

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Not looked yet.
    Unknown,
    Checking,
    /// There's nothing newer.
    Current,
    /// GitHub couldn't be reached, or the download was damaged.
    Failed,
    Downloading(String),
    /// Downloaded: only a restart (Windows) or a tap (Android) away.
    Ready(String),
    Installing(String),
    /// There's a newer version, but it can't be put in place from here.
    ByHand(String),
}

struct Updater {
    state: State,
    /// When the last check began, in seconds since 1970.
    checked: f64,
}

static UPDATER: Mutex<Updater> = Mutex::new(Updater { state: State::Unknown, checked: 0.0 });

/// This version of the game, such as "0.9.0". It's read from the main
/// Cargo.toml, because the Android app is built from a different one.
pub fn version() -> &'static str {
    static VERSION: OnceLock<&str> = OnceLock::new();
    VERSION.get_or_init(|| {
        let line = include_str!("../Cargo.toml").lines().find_map(|l| l.strip_prefix("version = "));
        line.map_or("0.0.0", |v| v.trim().trim_matches('"'))
    })
}

/// Whether this build can look for updates.
pub fn available() -> bool {
    cfg!(any(windows, target_os = "android")) || preview().is_some()
}

/// Debug builds only: MOBE_UPDATE=ready (or another state) shows the menus as
/// they are then, without going online.
fn preview() -> Option<State> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let next = || "9.9.9".to_string();
    Some(match std::env::var("MOBE_UPDATE").ok()?.as_str() {
        "checking" => State::Checking,
        "current" => State::Current,
        "failed" => State::Failed,
        "downloading" => State::Downloading(next()),
        "ready" => State::Ready(next()),
        "installing" => State::Installing(next()),
        "byhand" => State::ByHand(next()),
        _ => State::Unknown,
    })
}

pub fn state() -> State {
    preview().unwrap_or_else(|| UPDATER.lock().unwrap().state.clone())
}

fn set(state: State) {
    UPDATER.lock().unwrap().state = state;
}

/// Checks in the background if that hasn't been done for a while.
pub fn check_now_and_then() {
    // A clock set back shouldn't put it off for long either.
    if (now() - UPDATER.lock().unwrap().checked).abs() > CHECK_EVERY {
        check();
    }
}

/// Checks in the background, and downloads what it finds.
pub fn check() {
    if preview().is_some() || !available() {
        return;
    }
    let mut updater = UPDATER.lock().unwrap();
    if !matches!(updater.state, State::Unknown | State::Current | State::Failed) {
        return; // busy, or already found one
    }
    *updater = Updater { state: State::Checking, checked: now() };
    drop(updater);
    platform::in_background(|| {
        let result = look();
        set(result);
    });
}

fn now() -> f64 {
    macroquad::miniquad::date::now()
}

fn look() -> State {
    let Some(answer) = platform::download(LATEST) else { return State::Failed };
    let Some(release) = Release::parse(&String::from_utf8_lossy(&answer), FILE_ENDING) else { return State::Failed };
    let (Some(file), true) = (release.file, newer(&release.version, version())) else { return State::Current };
    let good = |bytes: &[u8]| sha256(bytes) == file.sha256;
    // It may still be there from last time, if it wasn't installed.
    if !platform::kept_update().is_some_and(|b| good(&b)) {
        set(State::Downloading(release.version.clone()));
        let Some(bytes) = platform::download(&file.url).filter(|b| good(b)) else { return State::Failed };
        if !platform::keep_update(&bytes) {
            return State::ByHand(release.version);
        }
    }
    State::Ready(release.version)
}

/// The player chose to update. Returns true if the game should now close.
pub fn go_ahead() -> bool {
    match state() {
        State::Ready(version) => {
            set(State::Installing(version.clone()));
            save::settle(); // starting the new version may end this one
            match platform::start_update() {
                Outcome::Close => return true,
                Outcome::Wait => {}
                Outcome::Failed => set(State::ByHand(version)),
            }
        }
        State::ByHand(_) => platform::open_page(DOWNLOAD_PAGE),
        _ => {}
    }
    false
}

/// Installing stopped, or may have. (If it works, it ends the game.) After a
/// cancelled one the player can try again.
#[cfg(target_os = "android")]
pub fn install_stopped(cancelled: bool) {
    if let State::Installing(version) = state() {
        set(if cancelled { State::Ready(version) } else { State::ByHand(version) });
    }
}

struct Release {
    version: String,
    /// None while the file for this system is still being built.
    file: Option<File>,
}

struct File {
    url: String,
    sha256: String,
}

impl Release {
    /// Reads GitHub's description of a release.
    fn parse(json: &str, ending: &str) -> Option<Release> {
        let v: serde_json::Value = serde_json::from_str(json).ok()?;
        let version = v["tag_name"].as_str()?.trim_start_matches('v').to_string();
        numbers(&version)?;
        let file = v["assets"].as_array()?.iter().find_map(|a| {
            a["name"].as_str().filter(|n| n.ends_with(ending))?;
            Some(File {
                url: a["browser_download_url"].as_str()?.to_string(),
                sha256: a["digest"].as_str()?.strip_prefix("sha256:")?.to_lowercase(),
            })
        });
        Some(Release { version, file })
    }
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let parts: Option<Vec<u32>> = version.split('.').map(|n| n.parse().ok()).collect();
    parts?.try_into().ok()
}

fn newer(a: &str, b: &str) -> bool {
    matches!((numbers(a), numbers(b)), (Some(a), Some(b)) if a > b)
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"{"tag_name": "v0.10.0", "assets": [
        {"name": "MoBeBubbleShooter-v0.10.0-android.apk", "digest": "sha256:AB12", "browser_download_url": "https://example.com/a"},
        {"name": "MoBeBubbleShooter-v0.10.0-windows-x64.exe", "digest": null, "browser_download_url": "https://example.com/w"}]}"#;

    #[test]
    fn the_version_is_the_one_in_cargo_toml() {
        assert_eq!(version(), env!("CARGO_PKG_VERSION"));
        assert!(numbers(version()).is_some());
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(newer("0.10.0", "0.9.9") && newer("1.0.0", "0.99.0") && newer("0.9.1", "0.9.0"));
        assert!(!newer("0.9.0", "0.9.0") && !newer("0.8.9", "0.9.0"));
        assert!(!newer("0.10", "0.9.0") && !newer("1.0.0-beta", "0.9.0") && !newer("", "0.9.0"));
    }

    #[test]
    fn reads_what_github_says() {
        let r = Release::parse(ANSWER, "-android.apk").unwrap();
        let file = r.file.unwrap();
        assert_eq!((r.version.as_str(), file.url.as_str(), file.sha256.as_str()), ("0.10.0", "https://example.com/a", "ab12"));
        // Without a checksum the file can't be trusted, so it isn't offered.
        assert!(Release::parse(ANSWER, "-windows-x64.exe").unwrap().file.is_none());
        assert!(Release::parse(ANSWER, "-mac.zip").unwrap().file.is_none());
        for bad in ["", "<html>", "{}", r#"{"message": "API rate limit exceeded"}"#, r#"{"tag_name": "nightly", "assets": []}"#] {
            assert!(Release::parse(bad, "-android.apk").is_none(), "{bad}");
        }
    }

    #[test]
    fn checksums_are_right() {
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    /// Goes online, so it only runs when asked for; the Windows build on
    /// GitHub does. Downloads the latest release the way the game does.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn downloads_the_latest_release() {
        let answer = platform::download(LATEST).expect("no answer from GitHub");
        let release = Release::parse(&String::from_utf8_lossy(&answer), FILE_ENDING).expect("an unexpected answer");
        // The file is missing for a few minutes after a release is published.
        if let Some(file) = release.file {
            let bytes = platform::download(&file.url).expect("no download");
            assert_eq!(sha256(&bytes), file.sha256);
        }
    }
}
