//! Game rules: shooting, landing, matching, specials, ice, stars, board bombs,
//! goals, scoring, rows, shot limits, timers, win/lose.

use crate::audio::{Audio, Sfx};
use crate::config::*;
use crate::daily;
use crate::dice::Dice;
use crate::effects::Effects;
use crate::grid::{Cell, Grid};
use crate::levels::{self, Goal, Level};
use crate::touch::{AimHistory, Finger};
use crate::ui::Input;
use macroquad::prelude::*;
use std::f32::consts::PI;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Endless,
    /// Like Endless with nothing pushing: no new rows, and no way to lose.
    Relaxed,
    /// As many points as possible before the time runs out.
    Rush,
    Level(usize),
    /// The board of this day (days since 1970).
    Daily(u32),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Status {
    Playing,
    Won,
    Lost,
}

/// What ran out when a game was lost, for the end screen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Loss {
    Room,
    Shots,
    Time,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ammo {
    Color(u8),
    /// Clears everything (stones included) within about two rings.
    Bomb,
    /// Becomes whichever neighbouring colour makes the biggest group.
    Rainbow,
    /// Repaints the group it hits in its own colour, then sticks like a normal bubble.
    Paint(u8),
}

#[derive(Clone)]
pub struct Shot {
    pub pos: Vec2,
    pub dir: Vec2,
    pub ammo: Ammo,
    /// Recent positions, newest last, for the motion trail.
    pub trail: Vec<Vec2>,
}

/// Totals for one game, or for every game ever played.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Tally {
    pub games: u32,
    pub shots: u32,
    pub popped: u32,
    pub dropped: u32,
    /// Most bubbles cleared by one shot.
    pub biggest: u32,
    /// Most shots in a row that cleared something.
    pub streak: u32,
}

impl Tally {
    pub fn add(&mut self, other: Tally) {
        self.games = self.games.saturating_add(other.games);
        self.shots = self.shots.saturating_add(other.shots);
        self.popped = self.popped.saturating_add(other.popped);
        self.dropped = self.dropped.saturating_add(other.dropped);
        self.biggest = self.biggest.max(other.biggest);
        self.streak = self.streak.max(other.streak);
    }

    pub fn to_text(self) -> String {
        [self.games, self.shots, self.popped, self.dropped, self.biggest, self.streak].map(|n| n.to_string()).join(",")
    }

    pub fn from_text(s: &str) -> Option<Self> {
        let n: Vec<u32> = s.split(',').map(|v| v.trim().parse().ok()).collect::<Option<_>>()?;
        let [games, shots, popped, dropped, biggest, streak] = n[..] else { return None };
        Some(Tally { games, shots, popped, dropped, biggest, streak })
    }
}

#[derive(Clone)]
pub struct Game {
    pub mode: Mode,
    /// The level being played; None in Endless.
    pub level: Option<Rc<Level>>,
    pub dice: Dice,
    pub goal: Goal,
    pub grid: Grid,
    pub fx: Effects,
    pub current: Ammo,
    pub next: Ammo,
    pub angle: f32,
    pub shot: Option<Shot>,
    pub score: u32,
    pub misses: u32,
    /// Non-popping shots before a new row; 0 = never.
    pub misses_per_row: u32,
    /// Shots remaining when the level has a limit.
    pub shots_left: Option<u32>,
    /// Seconds between ceiling drops (0 = off) and time since the last one.
    pub drop_every: f32,
    pub drop_clock: f32,
    /// Rush: seconds left to play.
    pub time_left: Option<f32>,
    /// Consecutive shots that cleared something.
    pub streak: u32,
    /// Endless mode: how many colours new rows may use.
    pub colors: u8,
    pub shots: u32,
    pub tally: Tally,
    pub stars_total: usize,
    pub stars_freed: usize,
    pub status: Status,
    pub loss: Option<Loss>,
    /// Stars earned (1-3) once a level is won.
    pub rating: u8,
    pub end_timer: f32,
    /// Where the current aim would land, and dots along the way.
    pub preview: Option<(usize, usize)>,
    pub aim_path: Vec<Vec2>,
    /// Bubbles the aimed shot would pop, blast or repaint, and those that
    /// would fall as a result.
    pub targets: Vec<(usize, usize)>,
    pub falling: Vec<(usize, usize)>,
    /// Bubbles that paint pots it pops would splash, and the new colours.
    pub splashed: Vec<(usize, usize, u8)>,
    /// Touch: a finger is aiming, so the guide is shown.
    pub aiming: bool,
    /// Touch: the finger has slid down to where lifting it won't shoot.
    pub cancelling: bool,
    grab: Grab,
    aims: AimHistory,
    /// Seconds a lifted shot will still wait for the previous one to land.
    fire_wait: f32,
    warned: bool,
    last_mouse: Vec2,
    /// Endless: how many of `ENDLESS_STEPS` have been reached.
    steps: usize,
    /// Relaxed: the game as it was before the last shot.
    before_shot: Option<Box<Game>>,
}

/// Rows and columns of some bubbles.
type Cells = Vec<(usize, usize)>;

/// What a shot would do, for the aim guide.
#[derive(Default)]
struct Outcome {
    /// Popped, blasted or repainted.
    hit: Cells,
    /// Left hanging, so they fall.
    falling: Cells,
    /// Splashed by paint pots, with their new colours.
    splashed: Vec<(usize, usize, u8)>,
}

/// What the finger took hold of when it touched down.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Grab {
    Nothing,
    Aim,
    /// The loaded or next bubble: lifting swaps them, sliding up aims instead.
    Bubbles,
}

/// Moves a point along `dir`, bouncing off the side walls.
pub fn advance(pos: &mut Vec2, dir: &mut Vec2, dist: f32) {
    *pos += *dir * dist;
    if pos.x < R {
        pos.x = 2.0 * R - pos.x;
        dir.x = dir.x.abs();
    }
    if pos.x > VW - R {
        pos.x = 2.0 * (VW - R) - pos.x;
        dir.x = -dir.x.abs();
    }
}

/// How far to follow an aim, in 4-pixel steps; further from a lower cannon.
fn trace_steps() -> usize {
    (450.0 * shooter_pos().y / SHOOTER_Y) as usize
}

pub fn dir_of(angle: f32) -> Vec2 {
    vec2(angle.cos(), -angle.sin())
}

impl Game {
    pub fn new(mode: Mode) -> Self {
        Self::with_dice(
            mode,
            match mode {
                Mode::Daily(day) => daily::dice(day),
                _ => Dice::random(),
            },
        )
    }

    /// A game whose every random choice comes from `dice`.
    pub fn with_dice(mode: Mode, dice: Dice) -> Self {
        let level = match mode {
            Mode::Endless | Mode::Relaxed | Mode::Rush => None,
            Mode::Level(i) => Some(Rc::new(levels::all()[i].clone())),
            Mode::Daily(day) => Some(Rc::new(daily::level(day))),
        };
        let mut game = Game {
            mode,
            level: level.clone(),
            dice,
            goal: Goal::Clear,
            grid: Grid::empty(),
            fx: Effects::new(),
            current: Ammo::Color(0),
            next: Ammo::Color(0),
            angle: PI / 2.0,
            shot: None,
            score: 0,
            misses: 0,
            misses_per_row: 6,
            shots_left: None,
            drop_every: 0.0,
            drop_clock: 0.0,
            time_left: (mode == Mode::Rush).then_some(RUSH_TIME),
            streak: 0,
            colors: MAX_COLORS as u8,
            shots: 0,
            tally: Tally { games: 1, ..Default::default() },
            stars_total: 0,
            stars_freed: 0,
            status: Status::Playing,
            loss: None,
            rating: 0,
            end_timer: 0.0,
            preview: None,
            aim_path: Vec::new(),
            targets: Vec::new(),
            falling: Vec::new(),
            splashed: Vec::new(),
            aiming: false,
            cancelling: false,
            grab: Grab::Nothing,
            aims: AimHistory::default(),
            fire_wait: 0.0,
            warned: false,
            last_mouse: Vec2::ZERO,
            steps: 0,
            before_shot: None,
        };
        match level {
            None => {
                for r in 0..6 {
                    for c in 0..game.grid.row_len(r) {
                        game.grid.cells[r][c] = Cell::Color(game.dice.roll(4) as u8);
                    }
                }
                game.colors = 4;
                if mode == Mode::Relaxed {
                    game.misses_per_row = 0;
                }
            }
            Some(level) => {
                game.grid = level.grid().unwrap_or_else(|e| panic!("level '{}' is malformed: {e}", level.name));
                game.goal = level.goal;
                game.misses_per_row = level.misses;
                game.shots_left = level.shots;
                game.drop_every = level.timer;
                game.stars_total = game.grid.count(|c| c == Cell::Star);
            }
        }
        game.current = Ammo::Color(game.pick_color());
        game.next = Ammo::Color(game.pick_color());
        game
    }

    // ----- Small helpers -------------------------------------------------------

    pub fn aim_dir(&self) -> Vec2 {
        dir_of(self.angle)
    }

    /// True when a new row is about to drop (next miss, or under 3 s on the timer).
    pub fn warning(&self) -> bool {
        self.status == Status::Playing
            && ((self.misses_per_row > 0 && self.misses + 1 >= self.misses_per_row)
                || (self.drop_every > 0.0 && self.drop_every - self.drop_clock < 3.0))
    }

    /// Score multiplier the next clearing shot would get.
    pub fn next_multiplier(&self) -> f32 {
        (1.0 + self.streak as f32 * 0.5).min(3.0)
    }

    pub fn stars_left(&self) -> usize {
        self.grid.count(|c| c == Cell::Star)
    }

    fn pick_from(&self, colors: &[u8]) -> u8 {
        colors[self.dice.roll(colors.len())]
    }

    /// Deals only colours still on the board, so every bubble is useful.
    fn pick_color(&self) -> u8 {
        let present = self.grid.colors_present();
        if present.is_empty() {
            self.dice.roll(self.colors as usize) as u8
        } else {
            self.pick_from(&present)
        }
    }

    fn random_special(&self) -> Ammo {
        match self.dice.roll(3) {
            0 => Ammo::Bomb,
            1 => Ammo::Rainbow,
            _ => Ammo::Paint(self.pick_color()),
        }
    }

    fn deal(&self) -> Ammo {
        if self.shots > 5 && self.dice.chance(SPECIAL_CHANCE) {
            self.random_special()
        } else {
            Ammo::Color(self.pick_color())
        }
    }

    /// Uses up the loaded bubble and loads the next one.
    fn take_ammo(&mut self) -> Ammo {
        let ammo = self.current;
        self.current = self.next;
        self.next = self.deal();
        self.shots += 1;
        self.tally.shots += 1;
        if let Some(s) = &mut self.shots_left {
            *s = s.saturating_sub(1);
        }
        ammo
    }

    /// Remembers this moment, so that the shot about to be fired can be taken
    /// back. Only in Relaxed, and only one shot deep.
    fn remember(&mut self) {
        if self.mode == Mode::Relaxed {
            self.before_shot = None;
            self.before_shot = Some(Box::new(self.clone()));
        }
    }

    pub fn can_undo(&self) -> bool {
        self.before_shot.is_some() && self.shot.is_none()
    }

    /// Goes back to before the last shot.
    pub fn undo(&mut self) {
        if let Some(before) = self.before_shot.take().filter(|_| self.shot.is_none()) {
            let (time, angle, last_mouse) = (self.fx.time, self.angle, self.last_mouse);
            *self = *before;
            self.fx = Effects::new();
            self.fx.time = time;
            self.angle = angle;
            self.last_mouse = last_mouse;
            self.release_touch();
        }
    }

    pub fn swap(&mut self) {
        std::mem::swap(&mut self.current, &mut self.next);
    }

    /// Where a shot at `angle` would come to rest (before snapping to a cell).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn trace(&self, angle: f32) -> Option<Vec2> {
        let mut pos = shooter_pos();
        let mut dir = dir_of(angle);
        // Much further than the guide shows: a flat shot bounces many times.
        for _ in 0..20 * trace_steps() {
            advance(&mut pos, &mut dir, 4.0);
            if self.grid.hits(pos) {
                return Some(pos);
            }
        }
        None
    }

    /// Fires at `angle` and resolves the shot immediately (no flight). Used by
    /// the automated test player.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn shoot_instant(&mut self, angle: f32, audio: &Audio) {
        self.angle = angle.clamp(MIN_ANGLE, PI - MIN_ANGLE);
        self.remember();
        let ammo = self.take_ammo();
        if let Some(p) = self.trace(self.angle) {
            self.land(p, ammo, audio);
        }
    }

    // ----- Per-frame update ----------------------------------------------------

    pub fn update(&mut self, input: &Input, audio: &Audio, dt: f32) {
        for s in self.fx.update(dt) {
            audio.play(s);
        }
        if self.status != Status::Playing {
            self.end_timer += dt;
            return;
        }

        let undo_click = self.mode == Mode::Relaxed && input.left && input.over(undo_button());
        if self.can_undo() && (undo_click || is_key_pressed(KeyCode::Z)) {
            self.undo();
            audio.play(Sfx::Click);
            return;
        }

        // Aim. The mouse takes over whenever it moves; arrow keys (Shift for
        // fine control) and the mouse wheel nudge the angle for precise shots.
        let mut touch_fire = false;
        let mut touch_swap = false;
        if touch_mode() {
            (touch_fire, touch_swap) = self.touch(input.finger);
        } else {
            if input.mouse.distance(self.last_mouse) > 0.5 {
                self.aim_at(input.mouse);
            }
            self.last_mouse = input.mouse;
        }
        let mut turn = 0.0;
        if is_key_down(KeyCode::Left) || is_key_down(KeyCode::A) {
            turn += 1.0;
        }
        if is_key_down(KeyCode::Right) || is_key_down(KeyCode::D) {
            turn -= 1.0;
        }
        let fine = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        self.angle += turn * if fine { KEY_AIM_FINE } else { KEY_AIM_SPEED } * dt;
        let wheel = mouse_wheel().1;
        if wheel != 0.0 {
            self.angle += wheel.signum() * WHEEL_AIM_STEP;
        }
        self.angle = self.angle.clamp(MIN_ANGLE, PI - MIN_ANGLE);
        self.compute_preview();

        // Debug builds only: 1 / 2 / 3 load a bomb / rainbow / paint bubble; 0 wins.
        #[cfg(debug_assertions)]
        if self.shot.is_none() {
            if is_key_pressed(KeyCode::Key1) {
                self.current = Ammo::Bomb;
            } else if is_key_pressed(KeyCode::Key2) {
                self.current = Ammo::Rainbow;
            } else if is_key_pressed(KeyCode::Key3) {
                self.current = Ammo::Paint(self.pick_color());
            }
            if is_key_pressed(KeyCode::Key0) && self.level.is_some() {
                self.win(audio); // debug: finish the level to test the end screen
                return;
            }
        }

        // The clock waits for the first shot, so there's time to look around.
        if self.shots > 0 {
            self.tick(dt, audio);
        }
        if self.status != Status::Playing {
            return;
        }

        let warn = self.warning();
        if warn && !self.warned {
            audio.play(Sfx::Warning);
        }
        self.warned = warn;

        // A finger lifted just before the last bubble landed still shoots.
        self.fire_wait = if touch_fire { TOUCH_FIRE_WAIT } else { self.fire_wait - dt };
        if self.shot.is_none() {
            let in_time = self.time_left != Some(0.0);
            let fire = in_time && ((input.left && !touch_mode() && !undo_click)
                || self.fire_wait > 0.0
                || is_key_pressed(KeyCode::Up)
                || is_key_pressed(KeyCode::W)
                || is_key_pressed(KeyCode::Enter));
            if fire {
                self.remember();
                let ammo = self.take_ammo();
                self.shot = Some(Shot { pos: shooter_pos(), dir: self.aim_dir(), ammo, trail: Vec::new() });
                self.fire_wait = 0.0;
                self.fx.recoil = 1.0;
                self.fx.muzzle = 1.0;
                audio.play(Sfx::Shoot);
            } else if input.right || touch_swap || is_key_pressed(KeyCode::Space) {
                self.swap();
                audio.play(Sfx::Click);
            }
        }

        // Move the shot in small steps so it can't tunnel through bubbles.
        if let Some(mut shot) = self.shot.take() {
            let total = SHOT_SPEED * dt;
            let steps = (total / (R * 0.4)).ceil().max(1.0) as usize;
            let step = total / steps as f32;
            shot.trail.push(shot.pos);
            if shot.trail.len() > 10 {
                shot.trail.remove(0);
            }
            let mut landed = false;
            for _ in 0..steps {
                advance(&mut shot.pos, &mut shot.dir, step);
                if self.grid.hits(shot.pos) {
                    landed = true;
                    break;
                }
            }
            if landed {
                self.land(shot.pos, shot.ammo, audio);
            } else {
                self.shot = Some(shot);
            }
        }
    }

    fn aim_at(&mut self, target: Vec2) {
        let d = target - shooter_pos();
        let mut a = (-d.y).atan2(d.x);
        if a < 0.0 {
            a = if d.x < 0.0 { PI - MIN_ANGLE } else { MIN_ANGLE };
        }
        self.angle = a;
    }

    /// Slide to aim, lift to shoot. Sliding down to the cannon before lifting
    /// cancels; tapping the bubbles swaps them. Returns (fire, swap).
    fn touch(&mut self, finger: Option<Finger>) -> (bool, bool) {
        let Some(f) = finger else {
            self.release_touch();
            return (false, false);
        };
        let now = self.fx.time;
        if f.pressed {
            self.aims.clear();
            let undo = self.can_undo() && undo_button().contains(f.start);
            self.grab = if undo || pause_button().contains(f.start) {
                Grab::Nothing
            } else if f.start.distance(shooter_pos()) < 46.0 || f.start.distance(next_pos()) < 48.0 {
                Grab::Bubbles
            } else {
                Grab::Aim
            };
        }
        let above = f.pos.y < shooter_pos().y - 45.0;
        if self.grab == Grab::Bubbles && above {
            self.grab = Grab::Aim;
        }
        self.aiming = self.grab == Grab::Aim && above && !f.cancelled;
        self.cancelling = self.grab == Grab::Aim && !above && !f.cancelled;

        let mut result = (false, false);
        if self.aiming {
            let at = if f.released { self.aims.settled(now, f.pos) } else { f.pos };
            self.aim_at(at);
            self.aims.push(now, f.pos);
            result.0 = f.released;
        }
        if f.released {
            result.1 = self.grab == Grab::Bubbles;
        }
        if f.released || f.cancelled {
            self.release_touch();
        }
        result
    }

    /// Forgets the finger without shooting (also used when the game pauses).
    pub fn release_touch(&mut self) {
        self.grab = Grab::Nothing;
        self.aiming = false;
        self.cancelling = false;
    }

    /// Advances the ceiling timer (levels with `timer:`) and Rush's clock.
    pub fn tick(&mut self, dt: f32, audio: &Audio) {
        if let (Some(left), Status::Playing) = (&mut self.time_left, self.status) {
            let before = *left;
            *left = (before - dt).max(0.0);
            if before > 10.0 && *left <= 10.0 {
                audio.play(Sfx::Warning);
                self.fx.callout("10 seconds!", WHITE, 40.0);
            }
            // A shot already in the air still counts.
            if *left == 0.0 && self.shot.is_none() {
                self.lose(Loss::Time, audio);
            }
        }
        if self.drop_every <= 0.0 || self.status != Status::Playing {
            return;
        }
        self.drop_clock += dt;
        if self.drop_clock >= self.drop_every {
            self.drop_clock = 0.0;
            self.add_row(audio);
            if self.grid.reached_death_row() {
                self.lose(Loss::Room, audio);
            }
        }
    }

    /// Traces the aim (with bounces) to find the landing cell and guide dots.
    fn compute_preview(&mut self) {
        self.aim_path.clear();
        self.targets.clear();
        self.falling.clear();
        self.splashed.clear();
        self.preview = None;
        let mut pos = shooter_pos();
        let mut dir = self.aim_dir();
        for i in 0..trace_steps() {
            advance(&mut pos, &mut dir, 4.0);
            if self.grid.hits(pos) {
                self.preview = self.grid.snap_cell(pos);
                if let Some(cell) = self.preview {
                    let o = self.outcome_at(cell, pos);
                    (self.targets, self.falling, self.splashed) = (o.hit, o.falling, o.splashed);
                }
                return;
            }
            if i > 8 && i % 5 == 0 {
                self.aim_path.push(pos);
            }
        }
    }

    /// What the loaded bubble would do if it landed at `pos` in the empty
    /// `cell`. Nothing at all if it would only stick.
    fn outcome_at(&self, (r, c): (usize, usize), pos: Vec2) -> Outcome {
        let mut grid = self.grid.clone();
        let seed = if self.current == Ammo::Bomb {
            grid.cells_within(grid.cell_pos(r, c), BOMB_RADIUS)
        } else {
            let mut repainted = Vec::new();
            let k = match self.current {
                Ammo::Color(k) => k,
                Ammo::Paint(k) => {
                    repainted = self.paint_group(r, c, pos);
                    for &(r, c) in &repainted {
                        grid.cells[r][c] = grid.cells[r][c].painted(k);
                    }
                    k
                }
                _ => match self.best_neighbor_color(r, c) {
                    Some(k) => k,
                    None => return Outcome::default(),
                },
            };
            grid.cells[r][c] = Cell::Color(k);
            let group = grid.group(r, c);
            if group.len() < 3 {
                return Outcome { hit: repainted, ..Default::default() };
            }
            group
        };
        let mut hit = grid.chain(seed);
        let painted = grid.splash(&hit);
        for &(r, c) in &hit {
            grid.cells[r][c] = Cell::Empty;
        }
        hit.retain(|&cell| cell != (r, c));
        let falling = grid.floating();
        let color = |(r, c): (usize, usize)| Some((r, c, grid.cells[r][c].matches_as()?));
        let splashed = painted.into_iter().filter(|cell| !falling.contains(cell)).filter_map(color).collect();
        Outcome { hit, falling, splashed }
    }

    // ----- Landing and resolution ------------------------------------------------

    pub fn land(&mut self, pos: Vec2, ammo: Ammo, audio: &Audio) {
        let Some((r, c)) = self.grid.snap_cell(pos) else { return };
        let cp = self.grid.cell_pos(r, c);
        audio.play(Sfx::Land);

        let mut cleared: Vec<(usize, usize)> = Vec::new();
        match ammo {
            Ammo::Bomb => {
                cleared = self.grid.cells_within(cp, BOMB_RADIUS);
                audio.play(Sfx::Bomb);
                self.fx.explosion(cp);
            }
            Ammo::Color(k) => self.place(r, c, k, pos),
            Ammo::Rainbow => {
                let k = self.best_neighbor_color(r, c).unwrap_or_else(|| self.pick_color());
                self.place(r, c, k, pos);
                for i in 0..MAX_COLORS as u8 {
                    self.fx.sparks(cp, palette(i), 3);
                }
                audio.play(Sfx::Paint);
            }
            Ammo::Paint(k) => {
                for (gr, gc) in self.paint_group(r, c, pos) {
                    self.grid.cells[gr][gc] = self.grid.cells[gr][gc].painted(k);
                    self.fx.sparks(self.grid.cell_pos(gr, gc), palette(k), 2);
                }
                self.place(r, c, k, pos);
                audio.play(Sfx::Paint);
            }
        }
        self.fx.bump(&self.grid, cp, if ammo == Ammo::Bomb { 2.5 } else { 1.0 });

        if ammo != Ammo::Bomb {
            let group = self.grid.group(r, c);
            if group.len() >= 3 {
                cleared = group;
            }
        }

        if cleared.is_empty() {
            self.streak = 0;
            if self.misses_per_row > 0 {
                self.misses += 1;
                if self.misses >= self.misses_per_row {
                    self.misses = 0;
                    self.add_row(audio);
                }
            }
        } else {
            self.clear(cleared, cp, audio);
        }
        self.after_move(audio);
    }

    fn place(&mut self, r: usize, c: usize, k: u8, impact: Vec2) {
        self.grid.cells[r][c] = Cell::Color(k);
        let from = impact - self.grid.cell_pos(r, c);
        self.fx.settle(r, c, from);
    }

    /// Neighbouring colour that would form the largest group from (r, c).
    fn best_neighbor_color(&self, r: usize, c: usize) -> Option<u8> {
        let mut grid = self.grid.clone();
        let mut best: Option<(u8, usize)> = None;
        let mut tried = Vec::new();
        for (nr, nc) in self.grid.neighbors(r, c) {
            if let Some(k) = self.grid.cells[nr][nc].matches_as() {
                if tried.contains(&k) {
                    continue;
                }
                tried.push(k);
                grid.cells[r][c] = Cell::Color(k);
                let n = grid.group(r, c).len();
                if best.is_none_or(|b| n > b.1) {
                    best = Some((k, n));
                }
            }
        }
        best.map(|b| b.0)
    }

    /// The group that paint landing at `pos` in (r, c) recolours: the one with
    /// the nearest neighbouring bubble.
    fn paint_group(&self, r: usize, c: usize, pos: Vec2) -> Vec<(usize, usize)> {
        let distance = |&(nr, nc): &(usize, usize)| self.grid.cell_pos(nr, nc).distance(pos);
        self.grid
            .neighbors(r, c)
            .into_iter()
            .filter(|&(nr, nc)| self.grid.cells[nr][nc].matches_as().is_some())
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .map_or(Vec::new(), |(nr, nc)| self.grid.group(nr, nc))
    }

    /// Resolves a successful shot. `seed` (a matched group or a bomb blast) is
    /// destroyed; board bombs next to anything destroyed go off in a chain; ice
    /// next to the destruction thaws; then anything left hanging drops.
    fn clear(&mut self, seed: Vec<(usize, usize)>, impact: Vec2, audio: &Audio) {
        let mut order = self.grid.chain(seed);
        let mut doomed = [[false; COLS]; ROWS];
        for &(r, c) in &order {
            doomed[r][c] = true;
        }
        let places = |kind: Cell| -> Vec<Vec2> {
            order.iter().filter(|&&(r, c)| self.grid.cells[r][c] == kind).map(|&(r, c)| self.grid.cell_pos(r, c)).collect()
        };
        let (blasts, bolts) = (places(Cell::Bomb), places(Cell::Bolt));

        // Thaw ice touching the destruction (ice inside a blast is destroyed instead).
        let mut thawed = Vec::new();
        for &(r, c) in &order {
            for (nr, nc) in self.grid.neighbors(r, c) {
                if let Cell::Ice(k) = self.grid.cells[nr][nc] {
                    if !doomed[nr][nc] {
                        self.grid.cells[nr][nc] = Cell::Color(k);
                        thawed.push((nr, nc));
                    }
                }
            }
        }
        for &(r, c) in &thawed {
            self.fx.thaw(self.grid.cell_pos(r, c));
        }
        if !thawed.is_empty() {
            audio.play(Sfx::Crack);
        }
        // Paint pots splash whatever coloured bubbles are left around them.
        for (r, c) in self.grid.splash(&order) {
            if let Some(k) = self.grid.cells[r][c].matches_as() {
                self.fx.sparks(self.grid.cell_pos(r, c), palette(k), 5);
            }
        }
        for &(r, c) in &order {
            if let Cell::Pot(k) = self.grid.cells[r][c] {
                self.fx.ring(self.grid.cell_pos(r, c), R * 1.5, palette(k), 0.45);
                audio.play(Sfx::Paint);
            }
        }
        for (i, &p) in blasts.iter().enumerate() {
            self.fx.blast(p, i as f32 * 0.08);
        }
        for (i, &p) in bolts.iter().enumerate() {
            self.fx.lightning(p, i as f32 * 0.08);
        }
        if !bolts.is_empty() {
            audio.play(Sfx::Zap);
        }
        if !blasts.is_empty() {
            audio.play(Sfx::Bomb);
        }

        let dist = |g: &Grid, &(r, c): &(usize, usize)| g.cell_pos(r, c).distance(impact);
        order.sort_by(|a, b| dist(&self.grid, a).total_cmp(&dist(&self.grid, b)));

        let mut stars = 0;
        for (i, &(r, c)) in order.iter().enumerate() {
            let look = self.grid.cells[r][c];
            stars += (look == Cell::Star) as usize;
            let p = self.grid.cell_pos(r, c) + self.fx.offset[r][c];
            self.grid.cells[r][c] = Cell::Empty;
            self.fx.clear_cell(r, c);
            self.fx.pop(p, look, i as f32 * POP_STAGGER, Some(Sfx::Pop(i.min(255) as u8)));
        }
        let pop_end = order.len() as f32 * POP_STAGGER;

        let dropped = self.grid.floating();
        for (i, &(r, c)) in dropped.iter().enumerate() {
            let look = self.grid.cells[r][c];
            stars += (look == Cell::Star) as usize;
            let p = self.grid.cell_pos(r, c) + self.fx.offset[r][c];
            self.grid.cells[r][c] = Cell::Empty;
            self.fx.clear_cell(r, c);
            let sound = (i == 0).then_some(Sfx::Drop);
            self.fx.fall(p, look, pop_end + 0.05 + i as f32 * 0.012, sound);
            if look == Cell::Star {
                self.fx.star_freed(p);
            }
        }

        // Scoring: 10 per pop, a squared bonus for big groups, 20 per dropped
        // bubble plus a squared chain bonus, 100 per star, all times the streak
        // multiplier.
        let n = order.len() as u32;
        let d = dropped.len() as u32;
        let big = if n > 3 { (n - 3) * (n - 3) * 10 } else { 0 };
        let base = n * 10 + big + d * 20 + d * d * 5 + stars as u32 * 100;
        let mult = self.next_multiplier();
        let points = (base as f32 * mult).round() as u32;
        self.score += points;
        self.streak += 1;
        self.tally.add(Tally { popped: n, dropped: d, biggest: n + d, streak: self.streak, ..Default::default() });
        self.stars_freed += stars;

        let at = impact + vec2(0.0, -10.0);
        self.fx.popup(at, format!("+{}", crate::ui::grouped(points)), WHITE, 26.0);
        if stars > 0 {
            audio.play(Sfx::Star);
            let left = self.stars_left();
            if left > 0 && self.goal == Goal::Stars {
                let s = if left == 1 { "" } else { "s" };
                self.fx.callout(format!("{left} star{s} to go"), ACCENT, 38.0);
            }
        } else if blasts.len() + bolts.len() >= 2 {
            self.fx.callout("Chain reaction!", ORANGE, 42.0);
        } else if d >= 5 {
            self.fx.callout("Avalanche!", palette(2), 46.0);
        } else if mult >= 2.0 {
            self.fx.callout(format!("Combo x{mult}!"), ACCENT, 44.0);
        } else if mult > 1.0 {
            self.fx.popup(at + vec2(0.0, 24.0), format!("Combo x{mult}"), ACCENT, 18.0);
        }
        if (n + d) as usize >= SPECIAL_THRESHOLD && self.status == Status::Playing {
            self.next = self.random_special();
            self.fx.popup(shooter_pos() + vec2(-105.0, -50.0), "Special!", ACCENT, 18.0);
            if let Some(left) = &mut self.time_left {
                *left = (*left + RUSH_BONUS).min(RUSH_TIME);
                self.fx.popup(vec2(VW / 2.0, 420.0), format!("+{RUSH_BONUS} seconds"), ACCENT, 28.0);
            }
            audio.play(Sfx::Special);
        }
    }

    /// Pushes the board down and fills a new top row.
    fn add_row(&mut self, audio: &Audio) {
        let palette_now: Vec<u8> = match self.mode {
            Mode::Endless | Mode::Relaxed | Mode::Rush => (0..self.colors).collect(),
            Mode::Level(_) | Mode::Daily(_) => {
                let p = self.grid.colors_present();
                if p.is_empty() { (0..MAX_COLORS as u8).collect() } else { p }
            }
        };
        let steps = self.steps_reached();
        let dice = &self.dice;
        self.grid.push_row(|| {
            let k = palette_now[dice.roll(palette_now.len())];
            match dice.roll(100) {
                0..=5 if steps.contains(&Step::Stones) => Cell::Stone,
                6..=8 if steps.contains(&Step::Bombs) => Cell::Bomb,
                9..=14 if steps.contains(&Step::Ice) => Cell::Ice(k),
                15..=20 if steps.contains(&Step::Chameleons) => Cell::Chameleon(k, k),
                21..=26 if steps.contains(&Step::Clocks) => Cell::Clock(k, CLOCK_SHOTS),
                27..=32 if steps.contains(&Step::Pots) => Cell::Pot(k),
                _ => Cell::Color(k),
            }
        });
        self.grid.turn_chameleons(false);
        self.fx.shift_down();
        self.fx.shake = 6.0;
        audio.play(Sfx::Row);
    }

    /// Relaxed: instead of losing, everything below the top few rows falls away,
    /// along with whatever was only held up from below.
    fn make_room(&mut self, audio: &Audio) {
        const KEEP: usize = 5;
        let mut kept = self.grid.clone();
        kept.cells[KEEP..].iter_mut().flatten().for_each(|cell| *cell = Cell::Empty);
        for (r, c) in kept.floating() {
            kept.cells[r][c] = Cell::Empty;
        }
        let gone: Vec<_> =
            self.grid.all_cells().filter(|&(r, c)| self.grid.cells[r][c].occupied() && !kept.cells[r][c].occupied()).collect();
        for (i, (r, c)) in gone.into_iter().enumerate() {
            let p = self.grid.cell_pos(r, c) + self.fx.offset[r][c];
            let look = self.grid.cells[r][c];
            self.grid.cells[r][c] = Cell::Empty;
            self.fx.clear_cell(r, c);
            self.fx.fall(p, look, i as f32 * 0.02, None);
        }
        self.fx.callout("Room to breathe", WHITE, 38.0);
        audio.play(Sfx::Drop);
    }

    fn lose(&mut self, why: Loss, audio: &Audio) {
        self.status = Status::Lost;
        self.loss = Some(why);
        self.fx.shake = 10.0;
        audio.play(Sfx::Lose);
    }

    fn goal_met(&self) -> bool {
        match (self.mode, self.goal) {
            (Mode::Endless | Mode::Relaxed | Mode::Rush, _) => false,
            (_, Goal::Clear) => !self.grid.has_colors(),
            (_, Goal::Stars) => self.stars_left() == 0,
            // Clearing the whole board also counts, so a score level can't stall.
            (_, Goal::Score(n)) => self.score >= n || !self.grid.has_colors(),
        }
    }

    fn win(&mut self, audio: &Audio) {
        // Everything still on the board tumbles off as a finale.
        let rest: Vec<_> = self.grid.all_cells().filter(|&(r, c)| self.grid.cells[r][c].occupied()).collect();
        for (i, (r, c)) in rest.into_iter().enumerate() {
            let p = self.grid.cell_pos(r, c) + self.fx.offset[r][c];
            let look = self.grid.cells[r][c];
            self.grid.cells[r][c] = Cell::Empty;
            self.fx.fall(p, look, 0.3 + i as f32 * 0.015, None);
        }
        let spare = self.shots_left.unwrap_or(0) * 50;
        self.score += CLEAR_BONUS + spare;
        let text = if spare > 0 { format!("Done! +{}", crate::ui::grouped(CLEAR_BONUS + spare)) } else { format!("Cleared! +{}", crate::ui::grouped(CLEAR_BONUS)) };
        self.fx.callout(text, ACCENT, 44.0);
        if let Some(level) = &self.level {
            self.rating = level.rating(self.shots);
        }
        self.status = Status::Won;
        audio.play(Sfx::Win);
    }

    fn after_move(&mut self, audio: &Audio) {
        if self.status != Status::Playing {
            return;
        }
        let stopped = self.grid.run_clocks();
        for &(r, c) in &stopped {
            self.fx.sparks(self.grid.cell_pos(r, c), STONE, 5);
        }
        if !stopped.is_empty() {
            audio.play(Sfx::Crack);
        }
        if self.goal_met() {
            self.win(audio);
            return;
        }
        if self.level.is_none() && !self.grid.has_colors() {
            self.score += CLEAR_BONUS;
            self.fx.callout(format!("Board clear! +{}", crate::ui::grouped(CLEAR_BONUS)), ACCENT, 40.0);
            self.update_difficulty();
            for _ in 0..5 {
                self.add_row(audio);
            }
            audio.play(Sfx::Special);
        }
        if self.grid.reached_death_row() {
            if self.mode == Mode::Relaxed {
                self.make_room(audio);
            } else {
                self.lose(Loss::Room, audio);
                return;
            }
        }
        if self.shots_left == Some(0) {
            self.lose(Loss::Shots, audio);
            return;
        }
        self.update_difficulty();
        self.grid.turn_chameleons(true);
        for (r, c) in self.grid.all_cells() {
            if let Cell::Chameleon(k, _) = self.grid.cells[r][c] {
                self.fx.sparks(self.grid.cell_pos(r, c), palette(k), 2);
            }
        }

        // Replace queued colours that have vanished from the board.
        let present = self.grid.colors_present();
        if !present.is_empty() {
            let fix = |a: Ammo| match a {
                Ammo::Color(k) if !present.contains(&k) => Ammo::Color(self.pick_from(&present)),
                Ammo::Paint(k) if !present.contains(&k) => Ammo::Paint(self.pick_from(&present)),
                other => other,
            };
            let (current, next) = (fix(self.current), fix(self.next));
            self.current = current;
            self.next = next;
        }
    }

    /// The changes that Endless has gone through so far (none in other modes).
    fn steps_reached(&self) -> Vec<Step> {
        let score = if self.mode == Mode::Endless { self.score } else { 0 };
        ENDLESS_STEPS.iter().filter(|s| score >= s.0).map(|s| s.1).collect()
    }

    /// Endless mode gets harder as the score climbs.
    pub fn update_difficulty(&mut self) {
        if self.mode != Mode::Endless {
            return;
        }
        let steps = self.steps_reached();
        let count = |step| steps.iter().filter(|&&s| s == step).count();
        self.colors = (4 + count(Step::Color)).min(MAX_COLORS) as u8;
        self.misses_per_row = 6 - count(Step::Faster) as u32;
        if steps.len() > self.steps {
            let text = match steps[steps.len() - 1] {
                Step::Color => "A new colour!",
                Step::Faster => "Rows come faster!",
                Step::Bombs => "Bombs are coming!",
                Step::Stones => "Stones are coming!",
                Step::Ice => "Ice is coming!",
                Step::Chameleons => "Chameleons are coming!",
                Step::Clocks => "Clocks are ticking!",
                Step::Pots => "Paint pots are coming!",
            };
            self.fx.callout(text, WHITE, 38.0);
        }
        self.steps = steps.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_game() -> Game {
        let mut g = Game::new(Mode::Endless);
        g.grid = Grid::empty();
        g
    }

    fn level_game(goal: Goal) -> Game {
        let mut g = Game::new(Mode::Level(0));
        g.grid = Grid::empty();
        g.goal = goal;
        g
    }

    #[test]
    fn endless_announces_each_step_once() {
        // Fixed dice: how many of each kind turn up is luck.
        let mut g = Game::with_dice(Mode::Endless, Dice::new(1));
        g.grid = Grid::empty();
        assert_eq!((g.colors, g.misses_per_row), (4, 6));
        g.score = 2_100;
        g.update_difficulty();
        assert_eq!((g.colors, g.fx.popups.len()), (5, 1));
        g.fx.popups.clear();
        g.update_difficulty();
        assert!(g.fx.popups.is_empty());
        g.score = 50_000;
        g.update_difficulty();
        assert_eq!((g.colors, g.misses_per_row), (6, 3));
        for _ in 0..12 {
            g.add_row(&Audio::silent());
        }
        let kinds: [fn(Cell) -> bool; 6] = [
            |c| c == Cell::Stone,
            |c| c == Cell::Bomb,
            |c| matches!(c, Cell::Ice(_)),
            |c| matches!(c, Cell::Chameleon(..)),
            |c| matches!(c, Cell::Clock(..)),
            |c| matches!(c, Cell::Pot(_)),
        ];
        assert!(kinds.iter().all(|&kind| g.grid.count(kind) > 0), "every kind turns up");
        let plain = g.grid.count(|c| matches!(c, Cell::Color(_)));
        assert!(plain * 2 > g.grid.count(|c| c.occupied()), "but most are plain");
    }

    #[test]
    fn three_in_a_row_pops_and_drops_hangers() {
        let mut g = empty_game();
        g.grid.cells[0][0] = Cell::Color(0);
        g.grid.cells[0][1] = Cell::Color(0);
        g.grid.cells[0][5] = Cell::Color(1);
        g.grid.cells[1][0] = Cell::Color(2); // hangs only from the red pair
        let at = g.grid.cell_pos(0, 2);
        g.land(at, Ammo::Color(0), &Audio::silent());
        assert!((0..3).all(|c| g.grid.cells[0][c] == Cell::Empty));
        assert_eq!(g.grid.cells[1][0], Cell::Empty, "unsupported bubble should fall");
        assert_eq!(g.score, 3 * 10 + 20 + 5);
        assert_eq!((g.tally.popped, g.tally.dropped, g.tally.biggest, g.tally.streak), (3, 1, 4, 1));
        assert_eq!(g.streak, 1);
        assert_eq!(g.status, Status::Playing);
    }

    #[test]
    fn relaxed_never_adds_rows_or_ends() {
        let mut g = Game::new(Mode::Relaxed);
        g.grid = Grid::empty();
        for r in 0..DEATH_ROW {
            g.grid.cells[r][3] = Cell::Color((r % 2) as u8);
        }
        // Stacked right across the line: the lower part falls instead.
        g.land(g.grid.cell_pos(DEATH_ROW, 3), Ammo::Color(5), &Audio::silent());
        assert_eq!(g.status, Status::Playing);
        assert_eq!(g.grid.count(Cell::occupied), 5);
        for _ in 0..20 {
            g.land(g.grid.cell_pos(0, 9), Ammo::Color(5), &Audio::silent());
        }
        assert!(g.grid.count(Cell::occupied) <= 25 && g.status == Status::Playing);
        // Clearing the board brings a new one.
        g.grid = Grid::empty();
        g.grid.cells[0][0] = Cell::Color(0);
        g.grid.cells[0][1] = Cell::Color(0);
        g.land(g.grid.cell_pos(0, 2), Ammo::Color(0), &Audio::silent());
        assert!(g.grid.count(Cell::occupied) > 50);
    }

    #[test]
    fn misses_add_a_row_and_keep_offsets() {
        let mut g = empty_game();
        g.grid.cells[0][3] = Cell::Color(1);
        let before = g.grid.cell_pos(0, 3);
        g.misses = g.misses_per_row - 1;
        let at = g.grid.cell_pos(1, 3);
        g.land(at, Ammo::Color(0), &Audio::silent());
        assert_eq!(g.misses, 0);
        assert_eq!(g.grid.cells[1][3], Cell::Color(1));
        assert_eq!(g.grid.cell_pos(1, 3).x, before.x);
        assert!((0..g.grid.row_len(0)).all(|c| g.grid.cells[0][c].occupied()));
    }

    #[test]
    fn clearing_a_level_wins() {
        let mut g = level_game(Goal::Clear);
        g.grid.cells[0][0] = Cell::Color(3);
        g.grid.cells[0][1] = Cell::Color(3);
        g.grid.cells[0][6] = Cell::Stone;
        let at = g.grid.cell_pos(0, 2);
        g.land(at, Ammo::Color(3), &Audio::silent());
        assert_eq!(g.status, Status::Won);
        assert!(!g.grid.all_cells().any(|(r, c)| g.grid.cells[r][c].occupied()));
        assert!(g.rating >= 1);
    }

    #[test]
    fn bomb_clears_stones_nearby() {
        let mut g = empty_game();
        for c in 0..COLS {
            g.grid.cells[0][c] = Cell::Stone;
        }
        g.grid.cells[0][0] = Cell::Color(1); // keeps the board "alive"
        let at = g.grid.cell_pos(1, 5);
        g.land(at, Ammo::Bomb, &Audio::silent());
        assert_eq!(g.grid.cells[0][5], Cell::Empty);
        assert_eq!(g.grid.cells[0][0], Cell::Color(1));
        assert!(g.score > 0);
    }

    #[test]
    fn rainbow_picks_the_best_colour() {
        let mut g = empty_game();
        g.grid.cells[0][0] = Cell::Color(2);
        g.grid.cells[0][1] = Cell::Color(2);
        g.grid.cells[0][3] = Cell::Color(4);
        let at = g.grid.cell_pos(0, 2);
        g.land(at, Ammo::Rainbow, &Audio::silent());
        assert_eq!(g.grid.cells[0][0], Cell::Empty);
        assert_eq!(g.grid.cells[0][3], Cell::Color(4));
    }

    #[test]
    fn paint_recolours_the_group_it_hits() {
        let mut g = empty_game();
        g.grid.cells[0][0] = Cell::Color(1);
        g.grid.cells[0][1] = Cell::Color(1);
        g.grid.cells[0][4] = Cell::Color(0);
        g.grid.cells[0][5] = Cell::Color(0);
        let at = g.grid.cell_pos(0, 2);
        g.land(at, Ammo::Paint(0), &Audio::silent());
        assert_eq!(g.grid.cells[0][0], Cell::Empty);
        assert_eq!(g.grid.cells[0][1], Cell::Empty);
        assert_eq!(g.grid.cells[0][4], Cell::Color(0));
    }

    #[test]
    fn the_aim_marks_exactly_what_would_pop() {
        let mut g = empty_game();
        g.grid.cells[0][0] = Cell::Color(0);
        g.grid.cells[0][1] = Cell::Color(0);
        g.grid.cells[0][3] = Cell::Color(1);
        let at = g.grid.cell_pos(0, 2);
        g.current = Ammo::Color(0);
        assert_eq!(g.outcome_at((0, 2), at).hit.len(), 2);
        g.current = Ammo::Rainbow;
        assert_eq!(g.outcome_at((0, 2), at).hit.len(), 2);
        g.current = Ammo::Color(1); // only two green: it would just stick
        assert!(g.outcome_at((0, 2), at).hit.is_empty());
        g.current = Ammo::Bomb;
        assert_eq!(g.outcome_at((0, 2), at).hit.len(), 3);
    }

    #[test]
    fn streak_multiplies_score() {
        let mut g = empty_game();
        g.grid.cells[0][8] = Cell::Color(5);
        for shot in 0..2 {
            let base = shot * 3;
            g.grid.cells[0][base] = Cell::Color(0);
            g.grid.cells[0][base + 1] = Cell::Color(0);
            let at = g.grid.cell_pos(0, base + 2);
            g.land(at, Ammo::Color(0), &Audio::silent());
        }
        assert_eq!(g.streak, 2);
        assert_eq!(g.score, 30 + 45);
    }

    #[test]
    fn ice_thaws_next_to_a_pop_and_does_not_match_before() {
        let mut g = empty_game();
        g.grid.cells[0][0] = Cell::Ice(0);
        g.grid.cells[0][1] = Cell::Ice(0);
        g.grid.cells[0][3] = Cell::Color(2);
        g.grid.cells[0][4] = Cell::Color(2);
        g.grid.cells[0][8] = Cell::Color(5);
        // Red next to the frozen reds: no match, it just sticks.
        g.land(g.grid.cell_pos(0, 2), Ammo::Color(0), &Audio::silent());
        assert_eq!(g.grid.cells[0][1], Cell::Ice(0));
        // Blue pop next to the stuck red does not reach the ice two cells away...
        g.land(g.grid.cell_pos(0, 5), Ammo::Color(2), &Audio::silent());
        assert_eq!(g.grid.cells[0][1], Cell::Ice(0));
        // ...but a red pop right next to it thaws it.
        g.grid.cells[1][2] = Cell::Color(0);
        g.land(g.grid.cell_pos(1, 3), Ammo::Color(0), &Audio::silent());
        assert_eq!(g.grid.cells[0][1], Cell::Color(0));
    }

    #[test]
    fn chameleons_change_after_every_shot_and_match_as_what_they_show() {
        let mut g = empty_game();
        g.grid.cells[0][0] = Cell::Chameleon(0, 0);
        g.grid.cells[0][1] = Cell::Color(2);
        g.grid.cells[0][11] = Cell::Color(0);
        g.grid.turn_chameleons(false);
        assert_eq!(g.grid.cells[0][0], Cell::Chameleon(0, 2));
        // A miss elsewhere: red turns blue.
        g.land(g.grid.cell_pos(0, 6), Ammo::Color(0), &Audio::silent());
        assert_eq!(g.grid.cells[0][0], Cell::Chameleon(2, 0));
        // Now it pops with the blue ones.
        g.land(g.grid.cell_pos(0, 2), Ammo::Color(2), &Audio::silent());
        assert!((0..3).all(|c| g.grid.cells[0][c] == Cell::Empty));
        // With one colour left it stays as it is, and still counts as one to clear.
        g.grid = Grid::empty();
        g.grid.cells[0][0] = Cell::Chameleon(3, 3);
        g.grid.turn_chameleons(true);
        assert_eq!(g.grid.cells[0][0], Cell::Chameleon(3, 3));
        assert!(g.grid.has_colors());
    }

    #[test]
    fn board_bombs_chain() {
        let mut g = empty_game();
        // Row 0: R R . @ G @ G G G G G P
        for c in 0..COLS {
            g.grid.cells[0][c] = Cell::Color(1);
        }
        g.grid.cells[0][0] = Cell::Color(0);
        g.grid.cells[0][1] = Cell::Color(0);
        g.grid.cells[0][2] = Cell::Empty;
        g.grid.cells[0][3] = Cell::Bomb;
        g.grid.cells[0][5] = Cell::Bomb;
        g.grid.cells[0][11] = Cell::Color(4);
        g.land(g.grid.cell_pos(0, 2), Ammo::Color(0), &Audio::silent());
        // The red pop sets off the first bomb, which sets off the second.
        assert_eq!(g.grid.cells[0][3], Cell::Empty);
        assert_eq!(g.grid.cells[0][5], Cell::Empty);
        assert_eq!(g.grid.cells[0][6], Cell::Empty);
        assert_eq!(g.grid.cells[0][11], Cell::Color(4));
    }

    #[test]
    fn lightning_clears_its_row_and_sets_off_what_it_touches() {
        let mut g = empty_game();
        for c in 0..COLS {
            g.grid.cells[0][c] = Cell::Color(4);
        }
        // Row 1: R R . = # G G B B G G, with another bolt below the far end.
        for (c, cell) in [(0, Cell::Color(0)), (1, Cell::Color(0)), (3, Cell::Bolt), (4, Cell::Stone), (9, Cell::Color(1))] {
            g.grid.cells[1][c] = cell;
        }
        g.grid.cells[2][9] = Cell::Bolt;
        g.grid.cells[2][10] = Cell::Color(3);
        g.land(g.grid.cell_pos(1, 2), Ammo::Color(0), &Audio::silent());
        assert!((0..g.grid.row_len(1)).all(|c| g.grid.cells[1][c] == Cell::Empty));
        assert!((0..COLS).all(|c| g.grid.cells[2][c] == Cell::Empty));
        assert!((0..COLS).all(|c| g.grid.cells[0][c] == Cell::Color(4)), "other rows stay");
    }

    #[test]
    fn dropping_all_stars_wins_a_star_level() {
        let mut g = level_game(Goal::Stars);
        g.grid.cells[0][0] = Cell::Color(0);
        g.grid.cells[0][1] = Cell::Color(0);
        g.grid.cells[0][6] = Cell::Color(3);
        g.grid.cells[1][0] = Cell::Star; // hangs from the red pair
        g.land(g.grid.cell_pos(0, 2), Ammo::Color(0), &Audio::silent());
        assert_eq!(g.stars_freed, 1);
        assert_eq!(g.status, Status::Won);
    }

    #[test]
    fn running_out_of_shots_loses() {
        let mut g = level_game(Goal::Clear);
        g.misses_per_row = 0;
        g.shots_left = Some(1);
        g.grid.cells[0][0] = Cell::Color(0);
        g.grid.cells[0][5] = Cell::Color(1);
        g.current = Ammo::Color(2);
        let angle = PI / 2.0;
        g.shoot_instant(angle, &Audio::silent());
        assert_eq!(g.status, Status::Lost);
        assert_eq!(g.loss, Some(Loss::Shots));
    }

    #[test]
    fn timer_drops_rows() {
        let mut g = level_game(Goal::Clear);
        g.grid.cells[0][0] = Cell::Color(0);
        g.drop_every = 5.0;
        g.tick(5.1, &Audio::silent());
        assert_eq!(g.grid.cells[1][0], Cell::Color(0));
    }

    fn finger(pos: Vec2, start: Vec2, pressed: bool, released: bool) -> Option<Finger> {
        Some(Finger { pos, start, pressed, released, cancelled: false })
    }

    #[test]
    fn sliding_aims_and_lifting_shoots() {
        let mut g = empty_game();
        let at = vec2(100.0, 300.0);
        assert_eq!(g.touch(finger(at, at, true, false)), (false, false));
        assert!(g.aiming && g.angle > PI / 2.0);
        let to = vec2(400.0, 300.0);
        g.touch(finger(to, at, false, false));
        assert!(g.angle < PI / 2.0);
        assert_eq!(g.touch(finger(to, at, false, true)), (true, false));
        assert!(!g.aiming);
    }

    #[test]
    fn sliding_down_to_the_cannon_cancels_the_shot() {
        let mut g = empty_game();
        let at = vec2(100.0, 300.0);
        g.touch(finger(at, at, true, false));
        let low = shooter_pos() + vec2(120.0, 20.0);
        g.touch(finger(low, at, false, false));
        assert!(g.cancelling && !g.aiming);
        assert_eq!(g.touch(finger(low, at, false, true)), (false, false));
    }

    #[test]
    fn tapping_the_bubbles_swaps_and_dragging_up_from_them_aims() {
        let mut g = empty_game();
        for at in [shooter_pos(), next_pos()] {
            assert_eq!(g.touch(finger(at, at, true, true)), (false, true));
        }
        let up = vec2(240.0, 200.0);
        g.touch(finger(shooter_pos(), shooter_pos(), true, false));
        assert_eq!(g.touch(finger(up, shooter_pos(), false, true)), (true, false));
    }

    #[test]
    fn a_cancelled_touch_or_the_pause_button_never_shoots() {
        let mut g = empty_game();
        let at = vec2(100.0, 300.0);
        g.touch(finger(at, at, true, false));
        let gone = Finger { pos: at, start: at, pressed: false, released: false, cancelled: true };
        assert_eq!(g.touch(Some(gone)), (false, false));
        let p = pause_button().center();
        assert_eq!(g.touch(finger(p, p, true, false)), (false, false));
        assert_eq!(g.touch(finger(at, p, false, true)), (false, false));
    }

    #[test]
    fn every_level_is_valid() {
        // Parsing validates layouts, attachment and goals; this makes sure it ran.
        assert!(levels::all().len() >= 10);
        for i in 0..levels::all().len() {
            let same_name = levels::all().iter().filter(|l| l.name == levels::all()[i].name).count();
            assert_eq!(same_name, 1, "two levels are called {}", levels::all()[i].name);
            let g = Game::new(Mode::Level(i));
            assert_eq!(g.status, Status::Playing);
        }
    }

    #[test]
    fn a_shot_can_be_taken_back_in_relaxed_only() {
        let look = |g: &Game| (g.grid.cells, g.current, g.next, g.score, g.shots, g.tally, g.dice.state());
        let mut g = Game::with_dice(Mode::Relaxed, Dice::new(7));
        assert!(!g.can_undo());
        for i in 0..40 {
            let before = look(&g);
            g.shoot_instant(0.4 + i as f32 * 0.05, &Audio::silent());
            let after = look(&g);
            assert!(before != after && g.can_undo());
            g.undo();
            assert!(look(&g) == before && !g.can_undo(), "only one shot back");
            // The same shot again goes the same way: undoing isn't a new roll of the dice.
            g.shoot_instant(0.4 + i as f32 * 0.05, &Audio::silent());
            assert!(look(&g) == after);
        }
        let mut g = Game::new(Mode::Endless);
        g.shoot_instant(1.5, &Audio::silent());
        assert!(!g.can_undo());
    }

    #[test]
    fn a_popped_pot_paints_its_neighbours() {
        let mut g = Game::new(Mode::Endless);
        // The pot (0, 2) pops with the reds. Around it: ice, a clock, a stone and another pot.
        g.grid = Grid::from_layout(&["RRIKBBGGGGGG", "BC#GGGGGGGG", "BBBB........"]).unwrap();
        g.clear(vec![(0, 0), (0, 1), (0, 2)], Vec2::ZERO, &Audio::silent());
        assert_eq!(g.grid.cells[0][2], Cell::Empty);
        assert_eq!(g.grid.cells[0][3], Cell::Pot(0), "a pot takes the colour and stays a pot");
        assert_eq!((g.grid.cells[1][1], g.grid.cells[1][2]), (Cell::Color(0), Cell::Stone));
        assert_eq!((g.grid.cells[0][4], g.grid.cells[1][3]), (Cell::Color(2), Cell::Color(1)), "only right next to it");
    }

    #[test]
    fn a_big_clear_in_rush_wins_time_even_at_the_last_moment() {
        for (left, after) in [(0.0, RUSH_BONUS), (60.0, 60.0 + RUSH_BONUS), (RUSH_TIME, RUSH_TIME)] {
            let mut g = Game::new(Mode::Rush);
            g.grid = Grid::from_layout(&["RRRRRRRRRRRR", "RRRRRGGBBYY"]).unwrap();
            g.time_left = Some(left);
            let below = g.grid.cell_pos(2, 2);
            g.land(below, Ammo::Color(0), &Audio::silent());
            assert_eq!((g.status, g.time_left), (Status::Playing, Some(after)));
        }
    }

    #[test]
    fn rush_ends_when_the_time_does_but_waits_for_a_shot_in_the_air() {
        let mut g = Game::new(Mode::Rush);
        g.tick(RUSH_TIME - 1.0, &Audio::silent());
        assert_eq!(g.status, Status::Playing);
        g.shot = Some(Shot { pos: shooter_pos(), dir: vec2(0.0, -1.0), ammo: Ammo::Color(0), trail: Vec::new() });
        g.tick(2.0, &Audio::silent());
        assert_eq!((g.status, g.time_left), (Status::Playing, Some(0.0)));
        g.shot = None;
        g.tick(0.1, &Audio::silent());
        assert_eq!((g.status, g.loss), (Status::Lost, Some(Loss::Time)));
    }

    #[test]
    fn clocks_match_until_they_turn_to_stone() {
        let land = |g: &mut Game, c: usize, k: u8| {
            let p = g.grid.cell_pos(0, c);
            g.land(p, Ammo::Color(k), &Audio::silent());
        };
        let mut g = empty_game();
        g.misses_per_row = 0;
        g.grid.cells[0][0] = Cell::Clock(0, 2);
        g.grid.cells[0][1] = Cell::Clock(0, 9);
        g.grid.cells[0][11] = Cell::Color(1);
        assert_eq!(g.grid.colored(), 3);
        land(&mut g, 6, 1);
        assert_eq!((g.grid.cells[0][0], g.grid.cells[0][1]), (Cell::Clock(0, 1), Cell::Clock(0, 8)));
        let mut late = g.clone();
        land(&mut late, 8, 1);
        assert_eq!((late.grid.cells[0][0], late.grid.cells[0][1]), (Cell::Stone, Cell::Clock(0, 7)));
        // In time, it pops like any other bubble of its colour.
        land(&mut g, 2, 0);
        assert!(!g.grid.cells[0][0].occupied() && !g.grid.cells[0][1].occupied());
    }

    #[test]
    fn the_aim_shows_exactly_what_a_shot_does() {
        let luck = Dice::new(5);
        let (mut checked, mut splashes) = (0, 0);
        for i in 0..levels::all().len() {
            let mut g = Game::with_dice(Mode::Level(i), Dice::new(i as u64));
            g.misses_per_row = 0;
            for _ in 0..25 {
                g.current = match luck.roll(6) {
                    0 => Ammo::Bomb,
                    1 => Ammo::Rainbow,
                    2 => Ammo::Paint(g.pick_color()),
                    _ => g.current,
                };
                let pos = g.trace(MIN_ANGLE + luck.roll(1000) as f32 / 1000.0 * (PI - 2.0 * MIN_ANGLE)).unwrap();
                let Some(cell) = g.grid.snap_cell(pos) else { break };
                let Outcome { hit, falling, splashed } = g.outcome_at(cell, pos);
                let before = g.grid.clone();
                let (ammo, score) = (g.current, g.score);
                g.land(pos, ammo, &Audio::silent());
                if g.status != Status::Playing {
                    break;
                }
                let cleared = g.score > score;
                for (r, c) in before.all_cells().filter(|&(r, c)| before.cells[r][c].occupied()) {
                    let shown = hit.contains(&(r, c)) || falling.contains(&(r, c));
                    assert_eq!(!g.grid.cells[r][c].occupied(), shown && cleared, "level {i}, {ammo:?} at {cell:?}, bubble {r},{c}");
                }
                for &(r, c, k) in &splashed {
                    assert_eq!(g.grid.cells[r][c].matches_as(), Some(k), "level {i}, {ammo:?} at {cell:?}, splash on {r},{c}");
                }
                // And no plain bubble changes colour without it being shown.
                for (r, c) in before.all_cells().filter(|cell| cleared && !hit.contains(cell)) {
                    if let (Cell::Color(old), Some(new)) = (before.cells[r][c], g.grid.cells[r][c].matches_as()) {
                        assert_eq!(old != new, splashed.contains(&(r, c, new)), "level {i}, {ammo:?} at {cell:?}, bubble {r},{c}");
                    }
                }
                splashes += splashed.len();
                checked += cleared as u32;
            }
        }
        assert!(checked > 200, "only {checked} shots cleared anything");
        assert!(splashes > 20, "only {splashes} bubbles splashed");
    }

    #[test]
    fn making_room_leaves_nothing_floating() {
        let mut g = Game::new(Mode::Relaxed);
        // The bubble on the right of the fifth row hangs on only from below.
        let rows = ["R..........", "R..........", "R..........", "R..........", "R..R.......", "RRRR......."];
        g.grid = Grid::empty();
        for (r, row) in rows.iter().enumerate() {
            for (c, ch) in row.chars().enumerate() {
                g.grid.cells[r][c] = Cell::from_char(ch).unwrap();
            }
        }
        assert!(g.grid.floating().is_empty());
        g.make_room(&Audio::silent());
        assert!(g.grid.floating().is_empty());
        assert_eq!(g.grid.count(|c| c.occupied()), 5, "the part still hanging from the top stays");
    }
}
