//! Automated test player, used to check every level can be won and to
//! measure how hard each one is. It plays with the real game rules: for each
//! shot it tries every distinct landing spot with both the loaded and the next
//! bubble on a copy of the game, scores the outcome, and (like a person) usually
//! but not always picks the best one.
//!
//! Balance report (about a minute in release mode):
//!   cargo test --release balance_report -- --ignored --nocapture

use crate::audio::Audio;
use crate::config::*;
use crate::game::{Game, Mode, Status};
use crate::grid::Cell;
use crate::levels;
use std::f32::consts::PI;

/// Seconds a person takes per shot, for levels with a ceiling timer.
const SECONDS_PER_SHOT: f32 = 2.5;
const ANGLES: usize = 90;
const MAX_SHOTS: u32 = 300;

/// How well the test player plays.
#[derive(Clone, Copy, Debug)]
pub struct Skill {
    /// Random noise added to each option's value (bigger = worse judgement).
    pub sloppy: f32,
    /// Chance of settling for the second-best option.
    pub second_best: f32,
    /// Aim error in radians, applied when actually shooting.
    pub aim_error: f32,
}

pub const STRONG: Skill = Skill { sloppy: 12.0, second_best: 0.12, aim_error: 0.004 };
pub const CASUAL: Skill = Skill { sloppy: 45.0, second_best: 0.3, aim_error: 0.014 };

#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub struct RunResult {
    pub won: bool,
    pub shots: u32,
    pub score: u32,
}

fn lowest_row(g: &Game) -> usize {
    g.grid.all_cells().filter(|&(r, c)| g.grid.cells[r][c].occupied()).map(|(r, _)| r).max().unwrap_or(0)
}

/// How good the position `after` is compared with `before`.
fn value(before: &Game, after: &Game, cell: (usize, usize)) -> f32 {
    match after.status {
        Status::Won => return 1.0e6,
        Status::Lost => return -1.0e6,
        Status::Playing => {}
    }
    let mut v = after.score.saturating_sub(before.score) as f32;
    v += (after.stars_freed - before.stars_freed) as f32 * 400.0;
    let coloured = |g: &Game| g.grid.colored() as f32;
    v += (coloured(before) - coloured(after)) * 4.0;
    // Building towards a match: reward joining same-coloured bubbles.
    if let Cell::Color(_) = after.grid.cells[cell.0][cell.1] {
        v += after.grid.group(cell.0, cell.1).len() as f32 * 6.0;
    }
    // Keep the stack away from the line.
    let low = lowest_row(after) as f32;
    let danger_from = DEATH_ROW as f32 - 5.0;
    if low > danger_from {
        v -= (low - danger_from).powi(2) * 25.0;
    }
    v
}

fn choose(g: &Game, skill: Skill) -> (f32, bool) {
    let audio = Audio::silent();
    let mut seen: Vec<(usize, usize)> = Vec::new();
    let mut options: Vec<(f32, f32, bool)> = Vec::new(); // (value, angle, swap)
    for i in 0..ANGLES {
        let angle = MIN_ANGLE + (PI - 2.0 * MIN_ANGLE) * i as f32 / (ANGLES - 1) as f32;
        let Some(hit) = g.trace(angle) else { continue };
        let Some(cell) = g.grid.snap_cell(hit) else { continue };
        if seen.contains(&cell) {
            continue;
        }
        seen.push(cell);
        for swap in [false, true] {
            if swap && g.next == g.current {
                continue;
            }
            let mut trial = g.clone();
            if swap {
                trial.swap();
            }
            trial.shoot_instant(angle, &audio);
            let noise = macroquad::rand::gen_range(0.0, 1.0) * skill.sloppy;
            options.push((value(g, &trial, cell) + noise, angle, swap));
        }
    }
    options.sort_by(|a, b| b.0.total_cmp(&a.0));
    // Like a person, occasionally settle for the second-best idea.
    let pick = if options.len() > 1 && macroquad::rand::gen_range(0.0, 1.0) < skill.second_best { 1 } else { 0 };
    options.get(pick).map(|o| (o.1, o.2)).unwrap_or((PI / 2.0, false))
}

/// Plays one game to the end.
pub fn play(mode: Mode, seed: u64, skill: Skill) -> RunResult {
    macroquad::rand::srand(seed);
    let audio = Audio::silent();
    let mut g = Game::new(mode);
    while g.status == Status::Playing && g.shots < MAX_SHOTS {
        let (angle, swap) = choose(&g, skill);
        if swap {
            g.swap();
        }
        let wobble = macroquad::rand::gen_range(-skill.aim_error, skill.aim_error);
        g.shoot_instant(angle + wobble, &audio);
        g.fx.particles.clear();
        g.fx.popups.clear();
        g.tick(SECONDS_PER_SHOT, &audio);
    }
    RunResult { won: g.status == Status::Won, shots: g.shots, score: g.score }
}

pub struct Report {
    pub win_rate: f32,
    pub median_shots: u32,
    pub p80_shots: u32,
}

pub fn evaluate(i: usize, runs: u32, skill: Skill) -> Report {
    let results: Vec<RunResult> = (0..runs).map(|k| play(Mode::Level(i), 1000 + k as u64 * 7919, skill)).collect();
    let mut win_shots: Vec<u32> = results.iter().filter(|r| r.won).map(|r| r.shots).collect();
    win_shots.sort();
    let pct = |v: &[u32], p: f32| if v.is_empty() { 0 } else { v[((v.len() - 1) as f32 * p).round() as usize] };
    Report {
        win_rate: win_shots.len() as f32 / runs as f32,
        median_shots: pct(&win_shots, 0.5),
        p80_shots: pct(&win_shots, 0.8),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// For score levels: how the casual player's score builds up shot by shot,
    /// to choose targets.  cargo test --release score_curve -- --ignored --nocapture
    #[test]
    #[ignore]
    fn score_curve() {
        let audio = Audio::silent();
        for (i, l) in levels::all().iter().enumerate() {
            if !matches!(l.goal, levels::Goal::Score(_)) {
                continue;
            }
            let marks = [5u32, 8, 10, 12, 15, 20];
            let mut at: Vec<Vec<u32>> = vec![Vec::new(); marks.len()];
            for k in 0..24u64 {
                macroquad::rand::srand(5000 + k * 31);
                let mut g = Game::new(Mode::Level(i));
                g.goal = levels::Goal::Score(u32::MAX);
                g.shots_left = None;
                while g.status == Status::Playing && g.shots < 20 {
                    let (angle, swap) = choose(&g, CASUAL);
                    if swap {
                        g.swap();
                    }
                    g.shoot_instant(angle, &audio);
                    g.fx.particles.clear();
                    g.fx.popups.clear();
                    g.tick(SECONDS_PER_SHOT, &audio);
                    if let Some(m) = marks.iter().position(|&m| m == g.shots) {
                        at[m].push(g.score);
                    }
                }
            }
            let med = |v: &mut Vec<u32>| {
                v.sort();
                if v.is_empty() { 0 } else { v[v.len() / 2] }
            };
            let row: Vec<String> = marks.iter().zip(at.iter_mut()).map(|(m, v)| format!("{m}:{}", med(v))).collect();
            println!("{} {:<20} {}", levels::label(i), l.name, row.join("  "));
        }
    }

    /// How long Endless and Rush last and how much they score.
    ///   cargo test --release endless_report -- --ignored --nocapture
    #[test]
    #[ignore]
    fn endless_report() {
        std::thread::scope(|s| {
            for (name, skill) in [("strong", STRONG), ("casual", CASUAL)] {
                for mode in [Mode::Endless, Mode::Rush] {
                    s.spawn(move || {
                        let runs: Vec<RunResult> = (0..24).map(|k| play(mode, 300 + k * 17, skill)).collect();
                        let pick = |f: fn(&RunResult) -> u32| {
                            let mut v: Vec<u32> = runs.iter().map(f).collect();
                            v.sort();
                            (v[v.len() / 4], v[v.len() / 2], v[v.len() * 3 / 4])
                        };
                        println!("{mode:?}, {name}: shots (quartiles) {:?}  score {:?}", pick(|r| r.shots), pick(|r| r.score));
                    });
                }
            }
        });
    }

    /// How each weekday's daily challenge plays, to set the pars in daily.rs.
    ///   cargo test --release daily_report -- --ignored --nocapture
    #[test]
    #[ignore]
    fn daily_report() {
        for weekday in 0..7 {
            let shots = |skill| {
                let runs: Vec<RunResult> = (0..24).map(|w| play(Mode::Daily(20_801 + weekday + 7 * w), w as u64, skill)).collect();
                let mut won: Vec<u32> = runs.iter().filter(|r| r.won).map(|r| r.shots).collect();
                won.sort();
                (won.len() * 100 / runs.len(), won[won.len() / 2], won[won.len() * 4 / 5])
            };
            let (strong, casual) = (shots(STRONG), shots(CASUAL));
            let name = crate::daily::level(20_801 + weekday).name;
            println!("{name:<32} strong (win%, shots, p80) {strong:?}  casual {casual:?}  par {}", ((strong.2 + casual.1) as f32 * 0.55).round());
        }
    }

    #[test]
    #[ignore]
    fn balance_report() {
        let runs: u32 = std::env::var("BOT_RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(24);
        let only: Option<usize> = std::env::var("BOT_WORLD").ok().and_then(|v| v.parse().ok());
        let all = levels::all();
        let ids: Vec<usize> = (0..all.len()).filter(|&i| only.is_none_or(|w| all[i].world + 1 == w)).collect();
        // Two worker threads; each level is independent.
        let chunks: Vec<Vec<usize>> = (0..2).map(|t| ids.iter().copied().filter(|i| i % 2 == t).collect()).collect();
        let mut rows: Vec<(usize, Report, Report)> = std::thread::scope(|s| {
            let handles: Vec<_> = chunks
                .into_iter()
                .map(|chunk| {
                    s.spawn(move || {
                        chunk.into_iter().map(|i| (i, evaluate(i, runs, STRONG), evaluate(i, runs, CASUAL))).collect::<Vec<_>>()
                    })
                })
                .collect();
            handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        rows.sort_by_key(|r| r.0);
        println!(
            "\n{:<6}{:<20}{:<10}|{:>6}{:>6}{:>5} |{:>6}{:>6}{:>5} |{:>5}{:>6}{:>6}",
            "level", "name", "goal", "win%", "shots", "p80", "win%", "shots", "p80", "par", "s.par", "s.lim"
        );
        println!("{:<36}|{:^17}|{:^17}|", "", "strong player", "casual player");
        let mut unwinnable = Vec::new();
        for (i, strong, casual) in &rows {
            let l = &all[*i];
            let goal = match l.goal {
                levels::Goal::Clear => "clear".to_string(),
                levels::Goal::Stars => "stars".to_string(),
                levels::Goal::Score(n) => format!("{n}"),
            };
            println!(
                "{:<6}{:<20}{:<10}|{:>5.0}%{:>6}{:>5} |{:>5.0}%{:>6}{:>5} |{:>5}{:>6}{:>6}",
                levels::label(*i),
                l.name,
                goal,
                strong.win_rate * 100.0,
                strong.median_shots,
                strong.p80_shots,
                casual.win_rate * 100.0,
                casual.median_shots,
                casual.p80_shots,
                l.par,
                ((strong.p80_shots + casual.median_shots) as f32 * 0.55).round() as u32,
                (casual.p80_shots as f32 * 1.2).round() as u32,
            );
            if strong.win_rate == 0.0 {
                unwinnable.push(levels::label(*i));
            }
        }
        assert!(unwinnable.is_empty(), "never won by the test player: {unwinnable:?}");
    }
}
