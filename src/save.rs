//! Best scores, unlocked levels and the sound setting, kept in a small text file:
//!   Windows: %APPDATA%\bubble_shooter\save.txt
//!   Android: the app's private storage (MainActivity.java sets XDG_DATA_HOME)
//!   Others:  ~/.local/share/bubble_shooter/save.txt

use std::path::{Path, PathBuf};

pub struct SaveData {
    pub endless_best: u32,
    /// Number of levels the player may pick (always at least 1).
    pub unlocked: usize,
    pub level_best: Vec<u32>,
    /// Best star rating (0-3) per level.
    pub level_stars: Vec<u8>,
    pub muted: bool,
    pub music: bool,
    /// Draw a symbol on each colour.
    pub symbols: bool,
}

/// Where the game keeps its files.
pub fn folder() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_DATA_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("bubble_shooter")
}

fn save_path() -> PathBuf {
    folder().join("save.txt")
}

/// Writes a new file and swaps it in, so being closed halfway through can't
/// leave a damaged one. Best-effort: a failed write just isn't kept.
pub fn write(path: &Path, text: &str) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

impl SaveData {
    pub fn load(levels: usize) -> Self {
        let mut s = SaveData {
            endless_best: 0,
            unlocked: 1,
            level_best: vec![0; levels],
            level_stars: vec![0; levels],
            muted: false,
            music: true,
            symbols: false,
        };
        if let Ok(text) = std::fs::read_to_string(save_path()) {
            for line in text.lines() {
                let Some((key, value)) = line.split_once('=') else { continue };
                match key.trim() {
                    "endless_best" => s.endless_best = value.trim().parse().unwrap_or(0),
                    "unlocked" => s.unlocked = value.trim().parse().unwrap_or(1),
                    "muted" => {
                        s.muted = value.trim() == "1";
                        // Saves from before there was music: if you wanted
                        // silence, you still do. A "music" line overrides it.
                        s.music = !s.muted;
                    }
                    "music" => s.music = value.trim() == "1",
                    "symbols" => s.symbols = value.trim() == "1",
                    "level_stars" => {
                        for (i, v) in value.split(',').enumerate().take(levels) {
                            s.level_stars[i] = v.trim().parse::<u8>().unwrap_or(0).min(3);
                        }
                    }
                    "level_best" => {
                        for (i, v) in value.split(',').enumerate().take(levels) {
                            s.level_best[i] = v.trim().parse().unwrap_or(0);
                        }
                    }
                    _ => {}
                }
            }
        }
        // Having beaten what used to be the last level opens a newer one.
        if s.unlocked < levels && s.unlocked > 0 && s.level_stars[s.unlocked - 1] > 0 {
            s.unlocked += 1;
        }
        s.unlocked = s.unlocked.clamp(1, levels.max(1));
        s
    }

    pub fn store(&self) {
        let bests: Vec<String> = self.level_best.iter().map(|b| b.to_string()).collect();
        let stars: Vec<String> = self.level_stars.iter().map(|b| b.to_string()).collect();
        let text = format!(
            "endless_best={}\nunlocked={}\nlevel_best={}\nlevel_stars={}\nmuted={}\nmusic={}\nsymbols={}\n",
            self.endless_best,
            self.unlocked,
            bests.join(","),
            stars.join(","),
            self.muted as u8,
            self.music as u8,
            self.symbols as u8
        );
        write(&save_path(), &text);
    }
}
