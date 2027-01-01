//! Unfinished games, kept next to the save file so closing the game (or
//! Android closing it in the background) doesn't lose them. There's one slot
//! for each way to play, and the file is rewritten after every shot.

use crate::config::*;
use crate::dice::Dice;
use crate::game::{Ammo, Game, Mode, Status, Tally};
use crate::grid::{Cell, Grid};
use crate::levels;
use crate::save;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Slot {
    Endless,
    Relaxed,
    Rush,
    Level,
    Daily,
}

impl Slot {
    pub fn of(mode: Mode) -> Self {
        match mode {
            Mode::Endless => Slot::Endless,
            Mode::Relaxed => Slot::Relaxed,
            Mode::Rush => Slot::Rush,
            Mode::Level(_) => Slot::Level,
            Mode::Daily(_) => Slot::Daily,
        }
    }

    fn path(self) -> PathBuf {
        save::folder().join(match self {
            Slot::Endless => "endless.txt",
            Slot::Relaxed => "relaxed.txt",
            Slot::Rush => "rush.txt",
            Slot::Level => "level.txt",
            Slot::Daily => "daily.txt",
        })
    }
}

/// An unfinished game and the best score from before it started.
pub struct Saved {
    pub game: Game,
    pub old_best: u32,
}

pub fn store(game: &Game, old_best: u32) {
    save::write(Slot::of(game.mode).path(), to_text(game, old_best));
}

pub fn forget(slot: Slot) {
    save::remove(slot.path());
}

/// The unfinished game in `slot`, unless there is none or it can't be read.
pub fn load(slot: Slot) -> Option<Saved> {
    save::settle();
    let saved = from_text(&std::fs::read_to_string(slot.path()).ok()?)?;
    (Slot::of(saved.game.mode) == slot).then_some(saved)
}

// ----- Text format -----------------------------------------------------------

fn ammo_text(a: Ammo) -> String {
    match a {
        Ammo::Color(k) => format!("color {k}"),
        Ammo::Paint(k) => format!("paint {k}"),
        Ammo::Bomb => "bomb".into(),
        Ammo::Rainbow => "rainbow".into(),
    }
}

fn parse_ammo(s: &str) -> Option<Ammo> {
    let color = |k: &str| k.parse::<u8>().ok().filter(|&k| (k as usize) < MAX_COLORS);
    match s.split_once(' ') {
        Some(("color", k)) => Some(Ammo::Color(color(k)?)),
        Some(("paint", k)) => Some(Ammo::Paint(color(k)?)),
        None if s == "bomb" => Some(Ammo::Bomb),
        None if s == "rainbow" => Some(Ammo::Rainbow),
        _ => None,
    }
}

fn to_text(g: &Game, old_best: u32) -> String {
    let mode = match g.mode {
        Mode::Endless => "endless".to_string(),
        Mode::Relaxed => "relaxed".to_string(),
        Mode::Rush => "rush".to_string(),
        // The name guards against a new version having changed the level list.
        Mode::Level(i) => format!("level {i} {}", levels::all()[i].name),
        Mode::Daily(day) => format!("daily {day}"),
    };
    let mut out = format!(
        "mode={mode}\nold_best={old_best}\nscore={}\nmisses={}\nstreak={}\nshots={}\nstars_freed={}\ndrop_clock={}\ncurrent={}\nnext={}\nparity={}\ndice={}\ntally={}\n",
        g.score,
        g.misses,
        g.streak,
        g.shots,
        g.stars_freed,
        g.drop_clock,
        ammo_text(g.current),
        ammo_text(g.next),
        g.grid.parity,
        g.dice.state(),
        g.tally.to_text(),
    );
    if let Some(n) = g.shots_left {
        out += &format!("shots_left={n}\n");
    }
    if let Some(t) = g.time_left {
        out += &format!("time_left={t}\n");
    }
    for r in 0..DEATH_ROW {
        let row: String = (0..g.grid.row_len(r)).map(|c| g.grid.cells[r][c].to_char()).collect();
        out += &format!("row={row}\n");
    }
    out
}

fn from_text(text: &str) -> Option<Saved> {
    let field = |key: &str| text.lines().find_map(|l| l.split_once('=').filter(|(k, _)| *k == key)).map(|(_, v)| v);
    let number = |key: &str| field(key)?.parse::<u32>().ok();

    let mode = match field("mode")? {
        "endless" => Mode::Endless,
        "relaxed" => Mode::Relaxed,
        "rush" => Mode::Rush,
        other if other.starts_with("daily ") => Mode::Daily(other[6..].parse().ok().filter(|&d| d < 100_000)?),
        other => {
            let (i, name) = other.strip_prefix("level ")?.split_once(' ')?;
            let i: usize = i.parse().ok()?;
            if levels::all().get(i)?.name != name {
                return None;
            }
            Mode::Level(i)
        }
    };
    let mut game = Game::new(mode);
    game.dice = Dice::new(field("dice")?.parse().ok()?);
    game.tally = Tally::from_text(field("tally")?)?;
    game.score = number("score")?;
    game.misses = number("misses")?;
    game.streak = number("streak")?;
    game.shots = number("shots")?;
    game.stars_freed = number("stars_freed")? as usize;
    game.drop_clock = field("drop_clock")?.parse::<f32>().ok().filter(|t| t.is_finite())?;
    game.current = parse_ammo(field("current")?)?;
    game.next = parse_ammo(field("next")?)?;
    if game.shots_left.is_some() {
        game.shots_left = Some(number("shots_left").filter(|&n| n > 0)?);
    }

    if game.time_left.is_some() {
        game.time_left = Some(field("time_left")?.parse().ok().filter(|t| (0.0..=RUSH_TIME).contains(t))?);
    }

    let mut grid = Grid::empty();
    grid.parity = (number("parity")? % 2) as usize;
    let rows: Vec<&str> = text.lines().filter_map(|l| l.strip_prefix("row=")).collect();
    if rows.len() != DEATH_ROW {
        return None;
    }
    for (r, row) in rows.into_iter().enumerate() {
        let cells: Vec<Cell> = row.chars().map(Cell::from_char).collect::<Option<_>>()?;
        if cells.len() != grid.row_len(r) {
            return None;
        }
        grid.cells[r][..cells.len()].copy_from_slice(&cells);
    }
    grid.turn_chameleons(false);
    game.grid = grid;
    game.update_difficulty();
    game.fx.popups.clear(); // whatever it announced isn't news
    let playable = game.status == Status::Playing && game.grid.has_colors() && game.grid.floating().is_empty();
    playable.then_some(Saved { game, old_best: number("old_best")? })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::Audio;

    #[test]
    fn a_game_survives_being_written_and_read() {
        for mode in [Mode::Endless, Mode::Relaxed, Mode::Rush, Mode::Level(4), Mode::Level(36), Mode::Level(42), Mode::Daily(20_812)] {
            let mut g = Game::new(mode);
            for i in 0..5 {
                g.shoot_instant(1.0 + i as f32 * 0.25, &Audio::silent());
            }
            g.next = Ammo::Paint(2);
            g.drop_clock = 3.5;
            assert_eq!(g.status, Status::Playing);
            let back = from_text(&to_text(&g, 77)).expect("readable");
            assert_eq!(back.old_best, 77);
            let b = back.game;
            assert_eq!(b.dice.roll(1_000_000), g.dice.roll(1_000_000));
            assert_eq!((b.mode, b.score, b.misses, b.streak, b.shots), (g.mode, g.score, g.misses, g.streak, g.shots));
            assert_eq!((b.current, b.next, b.shots_left, b.drop_clock), (g.current, g.next, g.shots_left, g.drop_clock));
            assert_eq!(b.tally, g.tally);
            assert_eq!((b.goal, b.stars_total, b.stars_freed), (g.goal, g.stars_total, g.stars_freed));
            assert!(b.grid.cells == g.grid.cells && b.grid.parity == g.grid.parity);
        }
    }

    /// Wild shooting in every mode, checking after each shot that the board
    /// makes sense and that the game could be closed and continued.
    #[test]
    fn random_play_never_breaks_the_rules() {
        let modes = (0..levels::all().len()).map(Mode::Level);
        let modes = modes.chain((0..14).map(|d| Mode::Daily(20_800 + d))).chain([Mode::Endless, Mode::Relaxed, Mode::Rush].repeat(30));
        for (seed, mode) in modes.enumerate() {
            let luck = Dice::new(seed as u64);
            // Fixed seeds, so a failure happens again on the next run.
            let mut g = Game::with_dice(mode, Dice::new(1_000 + seed as u64));
            // Start half of the open-ended games late, when everything turns up.
            if g.level.is_none() && seed % 4 < 2 {
                g.score = 20_000;
            }
            while g.status == Status::Playing && g.shots < 150 {
                if luck.chance(0.2) {
                    g.current = [Ammo::Bomb, Ammo::Rainbow, Ammo::Paint(luck.roll(6) as u8)][luck.roll(3)];
                }
                if luck.chance(0.3) {
                    g.swap();
                }
                g.shoot_instant(luck.roll(1000) as f32 / 1000.0 * 3.2, &Audio::silent());
                g.tick(1.5, &Audio::silent());
                g.fx.particles.clear();
                if g.status != Status::Playing {
                    break;
                }
                let at = format!("{mode:?} after {} shots", g.shots);
                assert_ne!(g.shots_left, Some(0), "{at}: out of shots but still playing");
                assert!(g.grid.floating().is_empty(), "{at}: something floats");
                assert!(!g.grid.reached_death_row(), "{at}: over the line but still playing");
                assert!(g.grid.has_colors(), "{at}: nothing left to shoot at");
                for r in 0..crate::config::ROWS {
                    let len = g.grid.row_len(r);
                    assert!(g.grid.cells[r][len..].iter().all(|c| !c.occupied()), "{at}: a bubble outside row {r}");
                }
                let text = to_text(&g, 0);
                let back = from_text(&text).unwrap_or_else(|| panic!("{at}: can't be continued\n{text}"));
                assert_eq!(to_text(&back.game, 0), text, "{at}: changed by saving");
            }
        }
    }

    /// However a file is damaged, it's either refused or gives a game that can
    /// be played, and never stops the program.
    #[test]
    fn scrambled_files_do_no_harm() {
        let luck = Dice::new(7);
        for mode in [Mode::Endless, Mode::Relaxed, Mode::Rush, Mode::Level(36), Mode::Level(62), Mode::Daily(20_812)] {
            let mut g = Game::with_dice(mode, Dice::new(1));
            g.shoot_instant(1.2, &Audio::silent());
            let good: Vec<char> = to_text(&g, 0).chars().collect();
            for _ in 0..400 {
                let mut text = good.clone();
                for _ in 0..1 + luck.roll(3) {
                    let at = luck.roll(text.len());
                    match luck.roll(4) {
                        0 => text[at] = good[luck.roll(good.len())],
                        1 => text[at] = char::from_u32(luck.roll(0xD000) as u32).unwrap(),
                        2 => drop(text.remove(at)),
                        _ => text.insert(at, (b'0' + luck.roll(10) as u8) as char),
                    }
                }
                if let Some(mut saved) = from_text(&text.iter().collect::<String>()) {
                    // Scores in the billions are only a problem for debug builds.
                    saved.game.score = saved.game.score.min(1_000_000);
                    for i in 0..5 {
                        if saved.game.status == Status::Playing {
                            saved.game.shoot_instant(0.6 + i as f32 * 0.4, &Audio::silent());
                            saved.game.tick(0.1, &Audio::silent());
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn damaged_files_are_ignored() {
        let good = to_text(&Game::new(Mode::Level(0)), 0);
        assert!(from_text(&good).is_some());
        assert!(from_text("").is_none());
        assert!(from_text(&good[..good.len() / 2]).is_none());
        assert!(from_text(&good.replace("Warm-up", "Renamed")).is_none());
        assert!(from_text(&good.replace("current=color", "current=colour")).is_none());
        assert!(from_text(&good.replacen("row=R", "row=?", 1)).is_none());
    }
}
