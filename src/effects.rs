//! Purely visual state: particles, floating text, wobble springs, shake,
//! flashes, shockwaves and cannon recoil. The game rules never read from here,
//! so effects can't change the outcome.

use crate::audio::Sfx;
use crate::config::*;
use crate::gfx;
use crate::grid::{Cell, Grid};
use macroquad::prelude::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// Waits `delay` drawn as a normal bubble, swells briefly, then bursts.
    Pop,
    /// Waits `delay`, then falls off the screen with a jelly wobble.
    Fall,
    Spark,
    /// Expanding outline ring.
    Ring,
    /// Spinning coloured fragment.
    Shard,
    /// Quick white flash.
    Flash,
    /// A jagged streak of lightning across the board at this height.
    Bolt,
}

#[derive(Clone)]
pub struct Particle {
    pub pos: Vec2,
    pub vel: Vec2,
    pub look: Cell,
    pub tint: Color,
    pub kind: Kind,
    pub delay: f32,
    pub life: f32,
    pub max_life: f32,
    pub size: f32,
    pub rot: f32,
    pub spin: f32,
    sound: Option<Sfx>,
}

impl Particle {
    /// 0 at birth, 1 at death.
    pub fn progress(&self) -> f32 {
        1.0 - (self.life / self.max_life).clamp(0.0, 1.0)
    }
    pub fn age(&self) -> f32 {
        self.max_life - self.life
    }
}

#[derive(Clone)]
pub struct Popup {
    pub pos: Vec2,
    pub text: String,
    pub color: Color,
    pub size: f32,
    pub life: f32,
    pub max_life: f32,
    /// Big centre-screen callouts don't drift upwards.
    pub big: bool,
}

impl Popup {
    /// Springy pop-in: grows from nothing, overshoots, settles at 1.
    pub fn scale(&self) -> f32 {
        let age = self.max_life - self.life;
        let s = 1.0 - (-age * 13.0).exp() * (age * 24.0).cos();
        s.max(0.0)
    }
}

#[derive(Clone)]
pub struct Effects {
    pub particles: Vec<Particle>,
    pub popups: Vec<Popup>,
    /// Per-cell draw offset, pulled back to zero by a spring.
    pub offset: [[Vec2; COLS]; ROWS],
    vel: [[Vec2; COLS]; ROWS],
    pub shake: f32,
    pub time: f32,
    pub flash: f32,
    pub shock_pos: Vec2,
    pub shock_t: f32,
    pub wobble: f32,
    pub recoil: f32,
    pub muzzle: f32,
}

pub fn look_color(look: Cell) -> Color {
    match look {
        Cell::Color(k) | Cell::Chameleon(k, _) | Cell::Clock(k, _) | Cell::Pot(k) => palette(k),
        _ => STONE,
    }
}

fn rand_range(lo: f32, hi: f32) -> f32 {
    macroquad::rand::gen_range(lo, hi)
}

impl Effects {
    pub fn new() -> Self {
        Effects {
            particles: Vec::new(),
            popups: Vec::new(),
            offset: [[Vec2::ZERO; COLS]; ROWS],
            vel: [[Vec2::ZERO; COLS]; ROWS],
            shake: 0.0,
            time: 0.0,
            flash: 0.0,
            shock_pos: Vec2::ZERO,
            shock_t: 99.0,
            wobble: 0.0,
            recoil: 0.0,
            muzzle: 0.0,
        }
    }

    fn particle(&mut self, kind: Kind, pos: Vec2, vel: Vec2, look: Cell, tint: Color, life: f32) -> &mut Particle {
        self.particles.push(Particle {
            pos,
            vel,
            look,
            tint,
            kind,
            delay: 0.0,
            life,
            max_life: life,
            size: 1.0,
            rot: 0.0,
            spin: 0.0,
            sound: None,
        });
        self.particles.last_mut().unwrap()
    }

    /// Advances everything; returns sounds that became due this frame.
    pub fn update(&mut self, dt: f32) -> Vec<Sfx> {
        let steps = (dt / EFFECTS_STEP - 0.001).ceil().max(1.0);
        (0..steps as u32).flat_map(|_| self.step(dt / steps)).collect()
    }

    fn step(&mut self, dt: f32) -> Vec<Sfx> {
        self.time += dt;
        self.shake = (self.shake - dt * 30.0).max(0.0);
        self.flash = (self.flash - dt * 2.5).max(0.0);
        self.shock_t += dt;
        self.wobble = (self.wobble - dt * 1.6).max(0.0);
        self.recoil = (self.recoil - dt * 6.0).max(0.0);
        self.muzzle = (self.muzzle - dt * 9.0).max(0.0);

        for r in 0..ROWS {
            for c in 0..COLS {
                let (o, v) = (self.offset[r][c], self.vel[r][c]);
                if o == Vec2::ZERO && v == Vec2::ZERO {
                    continue;
                }
                let a = -SPRING_K * o - SPRING_DAMP * v;
                let v = v + a * dt;
                let o = o + v * dt;
                if o.length_squared() < 0.01 && v.length_squared() < 0.5 {
                    self.offset[r][c] = Vec2::ZERO;
                    self.vel[r][c] = Vec2::ZERO;
                } else {
                    self.offset[r][c] = o;
                    self.vel[r][c] = v;
                }
            }
        }

        let mut sounds = Vec::new();
        let mut bursts = Vec::new();
        for p in &mut self.particles {
            if p.delay > 0.0 {
                p.delay -= dt;
                if p.delay > 0.0 {
                    continue;
                }
            }
            if let Some(s) = p.sound.take() {
                sounds.push(s);
            }
            p.life -= dt;
            if p.kind == Kind::Pop && p.life <= 0.0 {
                bursts.push((p.pos, p.look));
            }
            p.rot += p.spin * dt;
            match p.kind {
                Kind::Pop | Kind::Ring | Kind::Flash | Kind::Bolt => {}
                Kind::Fall => {
                    p.vel.y += GRAVITY * dt;
                    p.pos += p.vel * dt;
                }
                Kind::Spark | Kind::Shard => {
                    p.vel.y += 600.0 * dt;
                    p.vel *= 1.0 - 1.8 * dt;
                    p.pos += p.vel * dt;
                }
            }
        }
        self.particles.retain(|p| p.life > 0.0 && p.pos.y < layout().view.bottom() + 2.0 * R);
        for (pos, look) in bursts {
            self.burst(pos, look);
        }

        for p in &mut self.popups {
            p.life -= dt;
            if !p.big {
                p.pos.y -= 40.0 * dt;
            }
        }
        self.popups.retain(|p| p.life > 0.0);
        sounds
    }

    /// The moment a bubble bursts: flash, ring, shards and sparks.
    fn burst(&mut self, pos: Vec2, look: Cell) {
        let color = look_color(look);
        self.particle(Kind::Flash, pos, Vec2::ZERO, look, WHITE, 0.12);
        self.particle(Kind::Ring, pos, Vec2::ZERO, look, color, 0.35).size = R;
        let (shards, sparks) = if gfx::simple() { (4, 0) } else { (7, 3) };
        for _ in 0..shards {
            let a = rand_range(0.0, std::f32::consts::TAU);
            let v = vec2(a.cos(), a.sin()) * rand_range(120.0, 320.0);
            let p = self.particle(Kind::Shard, pos + v * 0.04, v, look, color, rand_range(0.4, 0.7));
            p.size = rand_range(4.0, 8.0);
            p.rot = rand_range(0.0, 360.0);
            p.spin = rand_range(-720.0, 720.0);
        }
        self.sparks(pos, WHITE, sparks);
    }

    pub fn pop(&mut self, pos: Vec2, look: Cell, delay: f32, sound: Option<Sfx>) {
        let p = self.particle(Kind::Pop, pos, Vec2::ZERO, look, WHITE, POP_TIME);
        p.delay = delay;
        p.sound = sound;
    }

    pub fn fall(&mut self, pos: Vec2, look: Cell, delay: f32, sound: Option<Sfx>) {
        let vel = vec2(rand_range(-90.0, 90.0), rand_range(-240.0, -60.0));
        let p = self.particle(Kind::Fall, pos, vel, look, WHITE, 3.0);
        p.delay = delay;
        p.sound = sound;
        p.rot = rand_range(0.0, 10.0); // wobble phase
    }

    pub fn sparks(&mut self, pos: Vec2, tint: Color, n: usize) {
        for _ in 0..n {
            let a = rand_range(0.0, std::f32::consts::TAU);
            let v = vec2(a.cos(), a.sin()) * rand_range(80.0, 260.0);
            let life = rand_range(0.3, 0.6);
            self.particle(Kind::Spark, pos, v, Cell::Empty, tint, life);
        }
    }

    pub fn ring(&mut self, pos: Vec2, radius: f32, tint: Color, life: f32) {
        self.particle(Kind::Ring, pos, Vec2::ZERO, Cell::Empty, tint, life).size = radius;
    }

    /// Bomb blast: screen flash, distortion shockwave and a big ring.
    pub fn explosion(&mut self, pos: Vec2) {
        self.flash = 0.18;
        self.shock_pos = pos;
        self.shock_t = 0.0;
        self.shake = 12.0;
        self.ring(pos, BOMB_RADIUS * 0.7, Color::new(1.0, 0.75, 0.3, 1.0), 0.45);
        self.particle(Kind::Flash, pos, Vec2::ZERO, Cell::Empty, ORANGE, 0.3).size = 4.0;
        let sparks = if gfx::simple() { 8 } else { 20 };
        self.sparks(pos, ORANGE, sparks * 3 / 2);
        self.sparks(pos, YELLOW, sparks);
    }

    /// A board bomb going off (optionally after a short delay, for chains).
    pub fn blast(&mut self, pos: Vec2, delay: f32) {
        self.shake = self.shake.max(7.0);
        let start = self.particles.len();
        self.ring(pos, BOARD_BOMB_RADIUS * 0.6, Color::new(1.0, 0.7, 0.3, 1.0), 0.4);
        self.particle(Kind::Flash, pos, Vec2::ZERO, Cell::Empty, ORANGE, 0.25).size = 2.2;
        self.sparks(pos, ORANGE, 16);
        self.sparks(pos, YELLOW, 8);
        for p in &mut self.particles[start..] {
            p.delay = delay;
        }
    }

    /// Lightning along a whole row.
    pub fn lightning(&mut self, pos: Vec2, delay: f32) {
        self.shake = self.shake.max(5.0);
        let start = self.particles.len();
        self.particle(Kind::Bolt, pos, Vec2::ZERO, Cell::Empty, LIGHTNING, 0.4).rot = rand_range(0.0, 100.0);
        self.particle(Kind::Flash, pos, Vec2::ZERO, Cell::Empty, LIGHTNING, 0.25).size = 2.0;
        self.sparks(pos, LIGHTNING, 14);
        for p in &mut self.particles[start..] {
            p.delay = delay;
        }
    }

    /// Ice cracking into a normal bubble.
    pub fn thaw(&mut self, pos: Vec2) {
        let ice = Color::new(0.8, 0.93, 1.0, 1.0);
        self.ring(pos, R * 0.8, ice, 0.3);
        for _ in 0..6 {
            let a = rand_range(0.0, std::f32::consts::TAU);
            let v = vec2(a.cos(), a.sin()) * rand_range(90.0, 220.0);
            let p = self.particle(Kind::Shard, pos, v, Cell::Empty, ice, rand_range(0.35, 0.6));
            p.size = rand_range(3.0, 6.0);
            p.rot = rand_range(0.0, 360.0);
            p.spin = rand_range(-600.0, 600.0);
        }
    }

    /// A star dropping free: golden sparkle trail.
    pub fn star_freed(&mut self, pos: Vec2) {
        self.ring(pos, R, ACCENT, 0.5);
        self.sparks(pos, ACCENT, 14);
        self.sparks(pos, WHITE, 6);
    }

    pub fn popup(&mut self, pos: Vec2, text: impl Into<String>, color: Color, size: f32) {
        self.popups.push(Popup { pos, text: text.into(), color, size, life: 1.1, max_life: 1.1, big: false });
    }

    /// Large centre-screen callout for combos and clears.
    pub fn callout(&mut self, text: impl Into<String>, color: Color, size: f32) {
        self.popups.retain(|p| !p.big);
        self.popups.push(Popup {
            pos: vec2(VW / 2.0, 330.0),
            text: text.into(),
            color,
            size,
            life: 1.2,
            max_life: 1.2,
            big: true,
        });
    }

    /// Nudges bubbles near an impact outward so the board wobbles.
    pub fn bump(&mut self, grid: &Grid, impact: Vec2, strength: f32) {
        let reach = 6.0 * R;
        for (r, c) in grid.all_cells() {
            if !grid.cells[r][c].occupied() {
                continue;
            }
            let d = grid.cell_pos(r, c) - impact;
            let len = d.length();
            if len > 1.0 && len < reach {
                self.vel[r][c] += d / len * 160.0 * (1.0 - len / reach) * strength;
            }
        }
    }

    /// Starts a freshly placed bubble at its impact point; the spring slides it home.
    pub fn settle(&mut self, r: usize, c: usize, from: Vec2) {
        self.offset[r][c] = from;
        self.vel[r][c] = Vec2::ZERO;
    }

    pub fn clear_cell(&mut self, r: usize, c: usize) {
        self.offset[r][c] = Vec2::ZERO;
        self.vel[r][c] = Vec2::ZERO;
    }

    /// Mirrors `Grid::push_row`: the whole board slides down from one row up.
    pub fn shift_down(&mut self) {
        for r in 0..ROWS {
            for c in 0..COLS {
                self.offset[r][c] = vec2(0.0, -ROW_H);
                self.vel[r][c] = Vec2::ZERO;
            }
        }
        self.wobble = 1.0;
    }

    /// Screen shake, plus a nervous jitter while a new row is about to drop.
    pub fn board_offset(&self, warning: bool) -> Vec2 {
        let t = self.time;
        let mut o = vec2((t * 53.0).sin(), (t * 41.0).cos()) * self.shake;
        if warning {
            o.x += (t * 32.0).sin() * 1.3;
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_low_frame_rate_keeps_effects_steady() {
        let after_a_second = |fps: u32| {
            let mut fx = Effects::new();
            fx.settle(0, 0, vec2(20.0, 0.0));
            fx.pop(Vec2::ZERO, Cell::Color(0), 0.5, Some(Sfx::Star));
            let mut sounds = 0;
            let mut furthest = 0.0f32;
            for _ in 0..fps {
                sounds += fx.update(1.0 / fps as f32).len();
                furthest = furthest.max(fx.offset[0][0].length());
            }
            assert!((fx.time - 1.0).abs() < 0.001);
            (sounds, furthest <= 20.0, fx.offset[0][0].length() < 0.5)
        };
        for fps in [60, 30, 15, 10] {
            assert_eq!(after_a_second(fps), (1, true, true), "{fps} frames a second");
        }
    }
}
