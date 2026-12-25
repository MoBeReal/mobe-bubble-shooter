//! Level catalogue, loaded from `assets/levels.txt` (compiled into the game).
//! The file's header comment documents the format.

use crate::grid::{Cell, Grid};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Goal {
    /// Clear every coloured bubble (frozen ones included).
    Clear,
    /// Free every star bubble by dropping or blasting it.
    Stars,
    /// Reach this score.
    Score(u32),
}

#[derive(Clone)]
pub struct Level {
    pub world: usize,
    pub name: String,
    pub goal: Goal,
    /// Non-popping shots before a new row drops in; 0 = never.
    pub misses: u32,
    /// Total shots allowed; None = unlimited.
    pub shots: Option<u32>,
    /// Seconds between ceiling drops; 0 = off.
    pub timer: f32,
    /// Shots for a 3-star finish; 0 = any win earns 3 stars.
    pub par: u32,
    /// Shown over the board until the first shot; empty = none.
    pub tip: String,
    pub rows: Vec<String>,
}

pub struct World {
    pub name: String,
    pub blurb: String,
    pub first: usize,
    pub count: usize,
}

pub struct Catalog {
    pub levels: Vec<Level>,
    pub worlds: Vec<World>,
}

const SOURCE: &str = include_str!("../assets/levels.txt");

pub fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| parse(SOURCE).unwrap_or_else(|e| panic!("assets/levels.txt: {e}")))
}

pub fn all() -> &'static [Level] {
    &catalog().levels
}

pub fn worlds() -> &'static [World] {
    &catalog().worlds
}

/// "2-7" style label for level index `i`.
pub fn label(i: usize) -> String {
    let level = &all()[i];
    let world = &worlds()[level.world];
    format!("{}-{}", level.world + 1, i - world.first + 1)
}

impl Level {
    pub fn grid(&self) -> Result<Grid, String> {
        let rows: Vec<&str> = self.rows.iter().map(|s| s.as_str()).collect();
        Grid::from_layout(&rows)
    }

    /// Finds mistakes that would make the level impossible or endless.
    pub fn check(&self) -> Result<(), String> {
        let grid = self.grid()?;
        if !grid.floating().is_empty() {
            return Err("some bubbles aren't attached to the ceiling".into());
        }
        match self.goal {
            Goal::Stars if grid.count(|c| c == Cell::Star) == 0 => return Err("goal is stars but there are none".into()),
            Goal::Clear if !grid.has_colors() => return Err("nothing to clear".into()),
            _ => {}
        }
        if self.misses == 0 && self.timer == 0.0 && self.shots.is_none() {
            return Err("needs misses, timer or shots so it can be lost".into());
        }
        Ok(())
    }

    /// Stars earned for winning in `shots` shots.
    pub fn rating(&self, shots: u32) -> u8 {
        if self.par == 0 || shots <= self.par {
            3
        } else if shots <= self.two_star_limit() {
            2
        } else {
            1
        }
    }

    /// The most shots that still earn two stars.
    fn two_star_limit(&self) -> u32 {
        self.par + (self.par / 4).max(3)
    }

    /// After `shots` shots, how many are left before the next star is lost, or
    /// None if finishing now can't cost any more stars.
    pub fn shots_before_star_lost(&self, shots: u32) -> Option<u32> {
        match self.rating(shots) {
            _ if self.par == 0 => None,
            3 => Some(self.par - shots),
            2 => Some(self.two_star_limit() - shots),
            _ => None,
        }
    }
}

pub fn parse(src: &str) -> Result<Catalog, String> {
    let mut levels: Vec<Level> = Vec::new();
    let mut worlds: Vec<World> = Vec::new();

    for (n, raw) in src.lines().enumerate() {
        let line_no = n + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        let err = |m: &str| format!("line {line_no}: {m}");
        if let Some((key, value)) = line.split_once(':') {
            let value = value.trim();
            let num = || value.parse::<u32>().map_err(|_| err(&format!("'{value}' is not a number")));
            match key.trim() {
                "world" => {
                    let (name, blurb) = value.split_once('|').unwrap_or((value, ""));
                    worlds.push(World {
                        name: name.trim().to_string(),
                        blurb: blurb.trim().to_string(),
                        first: levels.len(),
                        count: 0,
                    });
                    continue;
                }
                "level" => {
                    if worlds.is_empty() {
                        return Err(err("a 'world:' line must come before the first level"));
                    }
                    worlds.last_mut().unwrap().count += 1;
                    levels.push(Level {
                        world: worlds.len() - 1,
                        name: value.to_string(),
                        goal: Goal::Clear,
                        misses: 6,
                        shots: None,
                        timer: 0.0,
                        par: 0,
                        tip: String::new(),
                        rows: Vec::new(),
                    });
                    continue;
                }
                _ => {}
            }
            let Some(level) = levels.last_mut() else {
                return Err(err("setting outside a level"));
            };
            match key.trim() {
                "goal" => {
                    level.goal = match value.split_whitespace().collect::<Vec<_>>().as_slice() {
                        ["clear"] => Goal::Clear,
                        ["stars"] => Goal::Stars,
                        ["score", n] => Goal::Score(n.parse().map_err(|_| err("bad score"))?),
                        _ => return Err(err("goal must be 'clear', 'stars' or 'score N'")),
                    }
                }
                "misses" => level.misses = num()?,
                "shots" => level.shots = Some(num()?).filter(|&s| s > 0),
                "timer" => level.timer = num()? as f32,
                "par" => level.par = num()?,
                "tip" => level.tip = value.to_string(),
                other => return Err(err(&format!("unknown setting '{other}'"))),
            }
        } else {
            let Some(level) = levels.last_mut() else {
                return Err(err("board row outside a level"));
            };
            level.rows.push(line.chars().filter(|c| !c.is_whitespace()).collect());
        }
    }

    for (i, level) in levels.iter().enumerate() {
        level.check().map_err(|e| format!("level '{}' ({}): {e}", level.name, i + 1))?;
    }
    if levels.is_empty() {
        return Err("no levels".into());
    }
    Ok(Catalog { levels, worlds })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratings_follow_par() {
        for l in all() {
            assert_eq!(l.rating(0), 3, "{}", l.name);
            assert_eq!(l.rating(l.par), 3, "{}", l.name);
            if l.par > 0 {
                assert_eq!(l.rating(l.par + 1), 2, "{}", l.name);
                assert_eq!(l.rating(l.par + 100), 1, "{}", l.name);
                assert_eq!(l.shots_before_star_lost(0), Some(l.par));
                let more = l.shots_before_star_lost(l.par + 1).unwrap();
                assert_eq!(l.rating(l.par + 1 + more), 2);
                assert_eq!(l.rating(l.par + 2 + more), 1);
                assert_eq!(l.shots_before_star_lost(l.par + 100), None);
            }
        }
    }
}
