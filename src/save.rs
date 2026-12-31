//! Best scores, unlocked levels and the sound setting, kept in a small text file:
//!   Windows: %APPDATA%\bubble_shooter\save.txt
//!   Android: the app's private storage (MainActivity.java sets XDG_DATA_HOME)
//!   Others:  ~/.local/share/bubble_shooter/save.txt

use crate::config::VOLUME_STEPS;

/// How many daily wins to remember: a streak is counted from them.
const DAILY_LOG: usize = 400;

use crate::game::Tally;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};

pub struct SaveData {
    pub endless_best: u32,
    pub rush_best: u32,
    /// Number of levels the player may pick (always at least 1).
    pub unlocked: usize,
    pub level_best: Vec<u32>,
    /// Fewest shots each level was won in (0 = not known: not won, or won
    /// before version 0.8, which didn't keep it).
    pub level_shots: Vec<u32>,
    /// Best star rating (0-3) per level.
    pub level_stars: Vec<u8>,
    /// The last daily challenge beaten (days since 1970; 0 = none yet), with
    /// the fewest shots, best score and stars for it.
    pub daily_day: u32,
    pub daily_shots: u32,
    pub daily_best: u32,
    pub daily_stars: u8,
    /// Stars for the latest daily challenges beaten, whenever they were played.
    pub daily_log: Vec<(u32, u8)>,
    /// Days in a row up to and including `daily_day`.
    pub daily_streak: u32,
    pub longest_streak: u32,
    /// Everything ever played.
    pub totals: Tally,
    pub muted: bool,
    pub music: bool,
    /// Volume steps, 1 to VOLUME_STEPS.
    pub sound_level: u8,
    pub music_level: u8,
    /// Draw a symbol on each colour.
    pub symbols: bool,
    /// No shaking, flashing or bending of the screen.
    pub calm: bool,
    /// Less detail, for slower devices.
    pub simple: bool,
    /// Look for new versions without being asked.
    pub updates: bool,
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

/// Changes to files are made one after another on a thread of their own. They
/// come right when bubbles start to pop, and a slow disk would hold that up.
enum Job {
    Write(PathBuf, String),
    Remove(PathBuf),
    /// Everything before this is done.
    Tell(Sender<()>),
}

fn queue(job: Job) {
    static QUEUE: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
    let queue = QUEUE.get_or_init(|| {
        let (sender, jobs) = channel();
        std::thread::spawn(move || {
            for job in jobs {
                match job {
                    Job::Write(path, text) => write_now(&path, &text),
                    Job::Remove(path) => drop(std::fs::remove_file(path)),
                    Job::Tell(done) => drop(done.send(())),
                }
            }
        });
        Mutex::new(sender)
    });
    let _ = queue.lock().unwrap().send(job);
}

pub fn write(path: PathBuf, text: String) {
    queue(Job::Write(path, text));
}

pub fn remove(path: PathBuf) {
    queue(Job::Remove(path));
}

/// Waits until all changes so far are on disk: before reading, or closing the game.
pub fn settle() {
    let (sender, done) = channel();
    queue(Job::Tell(sender));
    let _ = done.recv();
}

/// Writes a new file and swaps it in, so being closed halfway through can't
/// leave a damaged one. Best-effort: a failed write just isn't kept.
fn write_now(path: &Path, text: &str) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

/// Whether a save file is complete. Every version has written these lines, and
/// a new line at the end.
fn whole(text: &str) -> bool {
    let has = |key: &str| text.lines().any(|l| l.starts_with(key));
    text.ends_with('\n') && has("unlocked=") && has("level_stars=")
}

impl SaveData {
    pub fn new(levels: usize) -> Self {
        SaveData {
            endless_best: 0,
            rush_best: 0,
            unlocked: 1,
            level_best: vec![0; levels],
            level_shots: vec![0; levels],
            level_stars: vec![0; levels],
            daily_day: 0,
            daily_shots: 0,
            daily_best: 0,
            daily_stars: 0,
            daily_log: Vec::new(),
            daily_streak: 0,
            longest_streak: 0,
            totals: Tally::default(),
            muted: false,
            music: true,
            sound_level: VOLUME_STEPS,
            music_level: VOLUME_STEPS,
            symbols: false,
            calm: false,
            simple: false,
            updates: true,
        }
    }

    /// Reads the save file, or the copy from an earlier start if a power cut
    /// or the like has damaged it.
    pub fn load(levels: usize) -> Self {
        let (main, spare) = (save_path(), save_path().with_extension("bak"));
        let read = |path: &Path| std::fs::read(path).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        let text = read(&main);
        if whole(&text) {
            let _ = std::fs::copy(&main, &spare);
            return SaveData::parse(&text, levels);
        }
        let older = read(&spare);
        SaveData::parse(if whole(&older) { &older } else { &text }, levels)
    }

    /// Takes what it can read and leaves the rest as in a new game.
    fn parse(text: &str, levels: usize) -> Self {
        let mut s = SaveData::new(levels);
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            match key.trim() {
                "endless_best" => s.endless_best = value.trim().parse().unwrap_or(0),
                "rush_best" => s.rush_best = value.trim().parse().unwrap_or(0),
                "unlocked" => s.unlocked = value.trim().parse().unwrap_or(1),
                "daily" => {
                    let n: Vec<u32> = value.split(',').filter_map(|v| v.trim().parse().ok()).collect();
                    if let [day, shots, best, stars, streak, longest] = n[..] {
                        s.daily_day = day;
                        s.daily_shots = shots;
                        s.daily_best = best;
                        s.daily_stars = stars.min(3) as u8;
                        s.daily_streak = streak;
                        s.longest_streak = longest;
                    }
                }
                "daily_log" => {
                    let entry = |e: &str| {
                        let (day, stars) = e.split_once(':')?;
                        Some((day.trim().parse().ok()?, stars.trim().parse::<u8>().ok()?.min(3)))
                    };
                    s.daily_log = value.split(',').filter_map(entry).collect();
                }
                "totals" => s.totals = Tally::from_text(value).unwrap_or_default(),
                "muted" => {
                    s.muted = value.trim() == "1";
                    // Saves from before there was music: if you wanted
                    // silence, you still do. A "music" line overrides it.
                    s.music = !s.muted;
                }
                "music" => s.music = value.trim() == "1",
                "calm" => s.calm = value.trim() == "1",
                "simple" => s.simple = value.trim() == "1",
                "updates" => s.updates = value.trim() != "0",
                "sound_level" => s.sound_level = value.trim().parse().unwrap_or(VOLUME_STEPS).clamp(1, VOLUME_STEPS),
                "music_level" => s.music_level = value.trim().parse().unwrap_or(VOLUME_STEPS).clamp(1, VOLUME_STEPS),
                "symbols" => s.symbols = value.trim() == "1",
                "level_stars" => {
                    for (i, v) in value.split(',').enumerate().take(levels) {
                        s.level_stars[i] = v.trim().parse::<u8>().unwrap_or(0).min(3);
                    }
                }
                "level_shots" => {
                    for (i, v) in value.split(',').enumerate().take(levels) {
                        s.level_shots[i] = v.trim().parse().unwrap_or(0);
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
        // Having beaten what used to be the last level opens a newer one.
        if s.unlocked < levels && s.unlocked > 0 && s.level_stars[s.unlocked - 1] > 0 {
            s.unlocked += 1;
        }
        s.unlocked = s.unlocked.clamp(1, levels.max(1));
        s
    }

    /// Notes a level won. Returns whether it's the best result there so far.
    pub fn level_won(&mut self, i: usize, shots: u32, score: u32, stars: u8) -> bool {
        let better = match self.level_shots[i] {
            // An earlier win without a count of its shots: go by the stars.
            0 => stars > self.level_stars[i],
            fewest => shots < fewest,
        };
        self.level_stars[i] = self.level_stars[i].max(stars);
        self.level_best[i] = self.level_best[i].max(score);
        self.level_shots[i] = if self.level_shots[i] == 0 { shots } else { self.level_shots[i].min(shots) };
        self.unlocked = self.unlocked.max(i + 2).min(self.level_best.len());
        better
    }

    /// Stars earned on `day`'s daily challenge, if it was beaten lately.
    pub fn daily_stars_on(&self, day: u32) -> Option<u8> {
        self.daily_log.iter().find(|e| e.0 == day).map(|e| e.1)
    }

    /// Notes a daily challenge beaten. An older day than the last one goes in
    /// the log, and can mend the streak.
    pub fn daily_won(&mut self, day: u32, shots: u32, score: u32, stars: u8) {
        let stars_before = self.daily_stars_on(day).unwrap_or(0);
        self.daily_log.retain(|e| e.0 != day);
        self.daily_log.push((day, stars.max(stars_before)));
        self.daily_log.sort();
        let extra = self.daily_log.len().saturating_sub(DAILY_LOG);
        self.daily_log.drain(..extra);
        if day == self.daily_day {
            self.daily_shots = self.daily_shots.min(shots);
            self.daily_best = self.daily_best.max(score);
            self.daily_stars = self.daily_stars.max(stars);
        } else if day > self.daily_day {
            self.daily_streak = if self.daily_day + 1 == day { self.daily_streak + 1 } else { 1 };
            self.daily_day = day;
            self.daily_shots = shots;
            self.daily_best = score;
            self.daily_stars = stars;
        }
        // Catching up on a missed day joins the days on both sides of it.
        let mut run = 0;
        while run < self.daily_day && self.daily_stars_on(self.daily_day - run).is_some() {
            run += 1;
        }
        self.daily_streak = self.daily_streak.max(run);
        self.longest_streak = self.longest_streak.max(self.daily_streak);
    }

    /// Days in a row, as long as today's board can still continue them.
    pub fn streak(&self, today: u32) -> u32 {
        if self.daily_day + 1 >= today { self.daily_streak } else { 0 }
    }

    pub fn store(&self) {
        let fewest: Vec<String> = self.level_shots.iter().map(|n| n.to_string()).collect();
        let bests: Vec<String> = self.level_best.iter().map(|b| b.to_string()).collect();
        let stars: Vec<String> = self.level_stars.iter().map(|b| b.to_string()).collect();
        let log: Vec<String> = self.daily_log.iter().map(|(day, stars)| format!("{day}:{stars}")).collect();
        let text = format!(
            "endless_best={}\nrush_best={}\nunlocked={}\nlevel_best={}\nlevel_stars={}\nlevel_shots={}\ndaily={},{},{},{},{},{}\ndaily_log={}\ntotals={}\nmuted={}\nmusic={}\nsymbols={}\ncalm={}\nsimple={}\nupdates={}\nsound_level={}\nmusic_level={}\n",
            self.endless_best,
            self.rush_best,
            self.unlocked,
            bests.join(","),
            stars.join(","),
            fewest.join(","),
            self.daily_day,
            self.daily_shots,
            self.daily_best,
            self.daily_stars,
            self.daily_streak,
            self.longest_streak,
            log.join(","),
            self.totals.to_text(),
            self.muted as u8,
            self.music as u8,
            self.symbols as u8,
            self.calm as u8,
            self.simple as u8,
            self.updates as u8,
            self.sound_level,
            self.music_level
        );
        write(save_path(), text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_complete_files_count_as_whole() {
        let good = "endless_best=5\nunlocked=2\nlevel_best=9\nlevel_stars=3\nmuted=0\n";
        assert!(whole(good));
        assert_eq!(SaveData::parse(good, 2).level_stars, [3, 0]);
        for damaged in ["", "\0\0\0\0", &good[..good.len() - 1], &good[..30]] {
            assert!(!whole(damaged), "{damaged:?}");
            assert!((1..=2).contains(&SaveData::parse(damaged, 2).unlocked));
        }
    }

    #[test]
    fn files_change_in_order() {
        let folder = std::env::temp_dir().join(format!("mobe-save-{}", std::process::id()));
        let path = folder.join("game.txt");
        for i in 0..50 {
            write(path.clone(), format!("{i}"));
        }
        settle();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "49");
        write(path.clone(), "again".into());
        remove(path.clone());
        settle();
        assert!(!path.exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_level_keeps_its_fewest_shots() {
        let mut s = SaveData::new(3);
        assert!(s.level_won(0, 12, 900, 2));
        assert!(!s.level_won(0, 12, 2000, 2) && !s.level_won(0, 15, 100, 1));
        assert!(s.level_won(0, 9, 100, 3));
        assert_eq!((s.level_shots[0], s.level_best[0], s.level_stars[0], s.unlocked), (9, 2000, 3, 2));
        // Won in an older version, which only kept the stars.
        s.level_stars[1] = 3;
        assert!(!s.level_won(1, 20, 100, 2), "worse than it was");
        assert_eq!((s.level_shots[1], s.level_stars[1]), (20, 3));
    }

    #[test]
    fn daily_wins_build_a_streak() {
        let mut s = SaveData::new(1);
        s.daily_won(100, 20, 500, 2);
        s.daily_won(100, 25, 900, 1);
        assert_eq!((s.daily_shots, s.daily_best, s.daily_stars, s.daily_streak), (20, 900, 2, 1));
        s.daily_won(101, 30, 100, 1);
        assert_eq!((s.daily_shots, s.daily_streak), (30, 2));
        s.daily_won(99, 1, 9999, 3); // an old board finished late
        assert_eq!((s.daily_day, s.daily_shots), (101, 30));
        assert_eq!((s.streak(101), s.streak(102), s.streak(103)), (3, 3, 0));
        s.daily_won(105, 10, 10, 1);
        assert_eq!((s.daily_streak, s.longest_streak), (1, 3));
        assert_eq!(s.daily_log, [(99, 3), (100, 2), (101, 1), (105, 1)]);
        for day in 106..120 {
            s.daily_won(day, 9, 9, 3);
        }
        assert_eq!((s.daily_stars_on(119), s.daily_stars_on(104)), (Some(3), None));
        // Days 102 to 104 are missing. Filling the gap joins everything up.
        assert_eq!(s.daily_streak, 15);
        s.daily_won(104, 9, 9, 1);
        s.daily_won(102, 9, 9, 1);
        assert_eq!(s.daily_streak, 16);
        s.daily_won(103, 9, 9, 1);
        assert_eq!((s.daily_streak, s.longest_streak, s.daily_day), (21, 21, 119));
        for day in 120..700 {
            s.daily_won(day, 9, 9, 3);
        }
        assert_eq!((s.daily_log.len(), s.daily_streak), (DAILY_LOG, 601), "still counted when the log is full");
    }
}
