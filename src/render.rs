//! All drawing: background, board, bubbles, specials, cannon, effects, HUD and
//! the menu screens. Post-processing (bloom, shockwave, vignette) is in gfx.rs.

use crate::awards::{self, Award};
use crate::config::*;
use crate::daily;
use crate::effects::Kind;
use crate::game::{Ammo, Game, Mode, Status};
use crate::gfx::{self, PostFx};
use crate::shapes::{
    draw_circle, draw_circle_lines, draw_line, draw_poly, draw_rectangle, draw_rectangle_ex, draw_triangle,
};
use crate::grid::Cell;
use crate::levels::{self, Goal};
use crate::save::SaveData;
use crate::ui::{self, Input};
use crate::update::{self, State};
use macroquad::prelude::*;

fn with_alpha(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, c.a * a.clamp(0.0, 1.0))
}

fn darker(c: Color, k: f32) -> Color {
    Color::new(c.r * k, c.g * k, c.b * k, c.a)
}

/// Cheap deterministic pseudo-random number in 0..1 for decoration.
fn hash(i: u32, salt: u32) -> f32 {
    let mut h = i.wrapping_mul(374_761_393) ^ salt.wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

thread_local! {
    static SYMBOLS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static CALM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Marks each colour with its own symbol, for players who can't tell all the
/// colours apart.
pub fn set_symbols(on: bool) {
    SYMBOLS.with(|s| s.set(on));
}

/// Leaves out shaking, flashing and bending of the screen.
pub fn set_calm(on: bool) {
    CALM.with(|c| c.set(on));
}

fn calm() -> bool {
    CALM.with(|c| c.get())
}

/// The symbol of colour `k`: triangle, square, ring, diamond, cross, bars.
/// Dark with a light edge, so it reads on every colour.
fn draw_symbol(pos: Vec2, k: u8, r: f32, alpha: f32) {
    if !SYMBOLS.with(|s| s.get()) {
        return;
    }
    let light = Color::new(1.0, 1.0, 1.0, 0.55 * alpha);
    let dark = Color::new(0.04, 0.05, 0.12, 0.88 * alpha);
    for (grow, color) in [(r * 0.09, light), (0.0, dark)] {
        let bar = |x: f32, y: f32, w: f32, h: f32| {
            let (w, h) = (w * r + 2.0 * grow, h * r + 2.0 * grow);
            draw_rectangle(pos.x + x * r - w / 2.0, pos.y + y * r - h / 2.0, w, h, color);
        };
        match k {
            0 => draw_poly(pos.x, pos.y + r * 0.08, 3, r * 0.52 + grow * 1.7, -90.0, color),
            1 => bar(0.0, 0.0, 0.7, 0.7),
            2 => draw_circle_lines(pos.x, pos.y, r * 0.33 - grow, r * 0.19 + 2.0 * grow, color),
            3 => draw_poly(pos.x, pos.y, 4, r * 0.52 + grow * 1.4, 0.0, color),
            4 => {
                bar(0.0, 0.0, 0.92, 0.24);
                bar(0.0, -0.29, 0.24, 0.34);
                bar(0.0, 0.29, 0.24, 0.34);
            }
            _ => {
                bar(0.0, -0.25, 0.8, 0.22);
                bar(0.0, 0.25, 0.8, 0.22);
            }
        }
    }
}

// ----- Bubbles -------------------------------------------------------------------

pub fn draw_bubble(pos: Vec2, color: Color, r: f32, alpha: f32) {
    gfx::ball(pos, r - 0.5, color, alpha, Vec2::ONE);
}

fn draw_stone(pos: Vec2, r: f32, alpha: f32) {
    gfx::ball(pos, r - 0.5, STONE, alpha, Vec2::ONE);
    let crack = with_alpha(darker(STONE, 0.45), alpha * 0.9);
    let s = r / 20.0;
    let p = |x: f32, y: f32| pos + vec2(x, y) * s;
    for (a, b) in [((-9.0, -8.0), (-1.0, 0.0)), ((-1.0, 0.0), (-5.0, 9.0)), ((-1.0, 0.0), (9.0, 3.0)), ((9.0, 3.0), (12.0, -2.0))] {
        let (a, b) = (p(a.0, a.1), p(b.0, b.1));
        draw_line(a.x, a.y, b.x, b.y, 2.0 * s, crack);
    }
}

pub fn draw_cell(pos: Vec2, cell: Cell, r: f32, alpha: f32) {
    let t = get_time() as f32;
    match cell {
        Cell::Color(k) => {
            draw_bubble(pos, palette(k), r, alpha);
            draw_symbol(pos, k, r, alpha);
        }
        Cell::Chameleon(k, next) => {
            draw_bubble(pos, palette(k), r, alpha);
            draw_symbol(pos, k, r * 0.72, alpha);
            // Dots of the colour it turns next, going round.
            for i in 0..3 {
                let a = t * 1.6 + i as f32 * std::f32::consts::TAU / 3.0;
                let p = pos + vec2(a.cos(), a.sin()) * r * 0.64;
                draw_circle(p.x, p.y, r * 0.25, Color::new(1.0, 1.0, 1.0, 0.9 * alpha));
                draw_circle(p.x, p.y, r * 0.18, with_alpha(palette(next), alpha));
            }
        }
        Cell::Clock(k, left) => {
            draw_bubble(pos, palette(k), r, alpha);
            draw_symbol(pos, k, r, alpha);
            // In the middle, or to the side when there's a symbol to leave visible.
            let (p, size) = if SYMBOLS.with(|s| s.get()) { (pos + vec2(r, r) * 0.45, r * 0.45) } else { (pos, r * 0.6) };
            let hurry = left <= 3;
            let beat = if hurry { 0.5 + 0.5 * (t * 7.0).sin() } else { 0.0 };
            draw_circle(p.x, p.y, size, Color::new(0.08 + 0.6 * beat, 0.08, 0.12, 0.85 * alpha));
            draw_circle_lines(p.x, p.y, size, r * 0.08, Color::new(1.0, 1.0, 1.0, 0.8 * alpha));
            ui::text_centered(&left.to_string(), p.x, p.y + size * 0.55, size * 1.55, with_alpha(WHITE, alpha));
        }
        Cell::Pot(k) => {
            draw_bubble(pos, palette(k), r, alpha);
            draw_symbol(pos, k, r, alpha);
            // A drop of paint in a white ring.
            let (p, size) = if SYMBOLS.with(|s| s.get()) { (pos + vec2(r, r) * 0.45, r * 0.45) } else { (pos, r * 0.62) };
            draw_circle(p.x, p.y, size, Color::new(1.0, 1.0, 1.0, 0.92 * alpha));
            let (c, d) = (with_alpha(palette(k), alpha), p + vec2(0.0, size * 0.2));
            draw_circle(d.x, d.y, size * 0.45, c);
            draw_triangle(d + vec2(-size * 0.41, -size * 0.18), d + vec2(size * 0.41, -size * 0.18), d - vec2(0.0, size * 0.98), c);
        }
        Cell::Stone => draw_stone(pos, r, alpha),
        Cell::Ice(k) => {
            draw_ice(pos, palette(k), r, alpha);
            draw_symbol(pos, k, r * 0.8, alpha);
        }
        Cell::Star => {
            let pulse = 0.5 + 0.5 * (t * 3.0 + pos.x * 0.05).sin();
            gfx::glow(pos, r * 2.0, Color::new(1.0, 0.85, 0.35, (0.25 + 0.2 * pulse) * alpha));
            gfx::ball(pos, r - 0.5, Color::new(1.0, 0.78, 0.22, 1.0), alpha, Vec2::ONE);
            draw_star(pos + vec2(0.0, r * 0.04), r * 0.62, Color::new(1.0, 1.0, 0.92, 0.95 * alpha), t * 0.6);
        }
        Cell::Bomb => {
            gfx::ball(pos, r - 0.5, Color::new(0.24, 0.2, 0.22, 1.0), alpha, Vec2::ONE);
            draw_circle_lines(pos.x, pos.y, r * 0.55, r * 0.1, Color::new(1.0, 0.35, 0.25, 0.55 * alpha));
            let base = pos + vec2(r * 0.28, -r * 0.7);
            let tip = pos + vec2(r * 0.55, -r * 0.98);
            draw_line(base.x, base.y, tip.x, tip.y, r * 0.14, Color::new(0.8, 0.66, 0.45, alpha));
            let flicker = 0.7 + 0.3 * (t * 23.0 + pos.x).sin();
            gfx::glow(tip, r * 0.7 * flicker, Color::new(1.0, 0.55, 0.15, 0.85 * alpha));
        }
        Cell::Bolt => {
            let pulse = 0.5 + 0.5 * (t * 5.0 + pos.x * 0.07).sin();
            gfx::glow(pos, r * 1.7, with_alpha(LIGHTNING, (0.2 + 0.15 * pulse) * alpha));
            gfx::ball(pos, r - 0.5, Color::new(0.2, 0.27, 0.5, 1.0), alpha, Vec2::ONE);
            // A zigzag: two slanted halves meeting in the middle.
            let p = |x: f32, y: f32| pos + vec2(x, y) * r;
            let c = Color::new(1.0, 0.95, 0.55, alpha);
            draw_triangle(p(0.18, -0.68), p(-0.42, 0.12), p(0.08, 0.12), c);
            draw_triangle(p(-0.18, 0.68), p(0.42, -0.12), p(-0.08, -0.12), c);
        }
        Cell::Empty => {}
    }
}

/// A coloured bubble seen through a layer of frost.
fn draw_ice(pos: Vec2, color: Color, r: f32, alpha: f32) {
    gfx::ball(pos, r - 0.5, color, alpha, Vec2::ONE);
    draw_circle(pos.x, pos.y, r - 1.5, Color::new(0.82, 0.93, 1.0, 0.5 * alpha));
    let line = Color::new(1.0, 1.0, 1.0, 0.75 * alpha);
    for i in 0..3 {
        let a = i as f32 * std::f32::consts::PI / 3.0 + 0.3;
        let d = vec2(a.cos(), a.sin()) * r * 0.5;
        draw_line(pos.x - d.x, pos.y - d.y, pos.x + d.x, pos.y + d.y, r * 0.08, line);
    }
    draw_circle_lines(pos.x, pos.y, r - 1.5, r * 0.1, Color::new(0.9, 0.97, 1.0, 0.85 * alpha));
    draw_circle(pos.x - r * 0.35, pos.y - r * 0.4, r * 0.16, Color::new(1.0, 1.0, 1.0, 0.7 * alpha));
}

/// Five-pointed star.
pub fn draw_star(c: Vec2, r: f32, color: Color, rot: f32) {
    let pt = |i: usize| {
        let a = rot - std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let rr = if i & 1 == 0 { r } else { r * 0.45 };
        c + vec2(a.cos(), a.sin()) * rr
    };
    for i in 0..10 {
        draw_triangle(c, pt(i), pt((i + 1) % 10), color);
    }
}

/// Three rating stars in a row; `earned` filled, the rest as outlines.
pub fn draw_rating(c: Vec2, size: f32, earned: u8, scale: [f32; 3]) {
    for (i, &k) in scale.iter().enumerate() {
        let p = c + vec2((i as f32 - 1.0) * size * 2.3, if i == 1 { -size * 0.35 } else { 0.0 });
        let s = size * k;
        if (i as u8) < earned {
            gfx::glow(p, s * 2.2, Color::new(1.0, 0.8, 0.3, 0.35));
            draw_star(p, s * 1.08, Color::new(0.55, 0.35, 0.05, 1.0), 0.0);
            draw_star(p, s, ACCENT, 0.0);
        } else {
            draw_star(p, size, Color::new(1.0, 1.0, 1.0, 0.13), 0.0);
        }
    }
}

fn draw_cell_squash(pos: Vec2, cell: Cell, r: f32, alpha: f32, squash: Vec2) {
    match cell {
        Cell::Color(k) => {
            gfx::ball(pos, r - 0.5, palette(k), alpha, squash);
            draw_symbol(pos, k, r, alpha);
        }
        other => draw_cell(pos, other, r, alpha),
    }
}

pub fn ammo_color(a: Ammo) -> Color {
    match a {
        Ammo::Color(k) | Ammo::Paint(k) => palette(k),
        Ammo::Bomb => ORANGE,
        Ammo::Rainbow => WHITE,
    }
}

pub fn draw_ammo(pos: Vec2, a: Ammo, r: f32, time: f32) {
    match a {
        Ammo::Color(k) => draw_cell(pos, Cell::Color(k), r, 1.0),
        Ammo::Bomb => {
            gfx::ball(pos, r - 0.5, Color::new(0.25, 0.25, 0.3, 1.0), 1.0, Vec2::ONE);
            let base = pos + vec2(r * 0.3, -r * 0.72);
            let tip = pos + vec2(r * 0.62, -r * 1.02);
            draw_line(base.x, base.y, tip.x, tip.y, r * 0.16, Color::new(0.8, 0.66, 0.45, 1.0));
            let flicker = 0.75 + 0.25 * (time * 31.0).sin() * (time * 17.0).cos();
            gfx::glow(tip, r * 0.9 * flicker, Color::new(1.0, 0.6, 0.15, 0.9));
            draw_circle(tip.x, tip.y, r * 0.13, Color::new(1.0, 0.95, 0.7, 1.0));
        }
        Ammo::Rainbow => {
            gfx::glow(pos, r * 1.9, Color::new(1.0, 1.0, 1.0, 0.18 + 0.08 * (time * 5.0).sin()));
            gfx::rainbow(pos, r - 0.5, time);
        }
        Ammo::Paint(k) => {
            gfx::glow(pos, r * 1.7, with_alpha(palette(k), 0.35));
            draw_bubble(pos, palette(k), r, 1.0);
            let pulse = 0.55 + 0.08 * (time * 6.0).sin();
            draw_circle_lines(pos.x, pos.y, r * pulse, r * 0.14, WHITE);
            draw_circle(pos.x, pos.y, r * 0.17, WHITE);
            draw_symbol(pos, k, r * 0.8, 1.0);
        }
    }
}

// ----- Background ------------------------------------------------------------------

/// The sky at the top of the menus and of Endless.
const SKY: Color = Color::new(0.11, 0.14, 0.27, 1.0);

/// Each world has its own.
fn world_sky(world: usize) -> Color {
    match world {
        1 => Color::new(0.18, 0.12, 0.29, 1.0),  // Stars: violet
        2 => Color::new(0.06, 0.18, 0.26, 1.0),  // Ice and Fire: cold teal
        3 => Color::new(0.24, 0.11, 0.17, 1.0),  // Pressure: deep red
        4 => Color::new(0.07, 0.19, 0.16, 1.0),  // Chameleons: jungle green
        5 => Color::new(0.14, 0.18, 0.28, 1.0),  // Storm: steel blue
        6 => Color::new(0.2, 0.18, 0.09, 1.0),   // Clockwork: old brass
        7 => Color::new(0.23, 0.13, 0.24, 1.0),  // Paint Shop: mauve
        8 => Color::new(0.24, 0.15, 0.14, 1.0),  // Gallery: warm wood
        _ => SKY,
    }
}

fn sky_of(g: &Game) -> Color {
    match (g.mode, &g.level) {
        (Mode::Level(_), Some(level)) => world_sky(level.world),
        (Mode::Daily(_), _) => Color::new(0.2, 0.14, 0.23, 1.0), // plum
        (Mode::Rush, _) => Color::new(0.27, 0.15, 0.08, 1.0),    // ember orange
        (Mode::Relaxed, _) => Color::new(0.1, 0.18, 0.24, 1.0),  // soft sea blue
        _ => SKY,
    }
}

pub fn draw_background(t: f32, sky: Color) {
    let view = layout().view;
    gfx::gradient(view, sky);
    if gfx::simple() {
        return;
    }
    // Slowly rising, out-of-focus light blobs.
    for i in 0..16u32 {
        let span = view.h + 240.0;
        let speed = 5.0 + hash(i, 1) * 12.0;
        let y = view.bottom() + 120.0 - (t * speed + hash(i, 2) * span) % span;
        let x = hash(i, 3) * VW + (t * 0.3 + i as f32).sin() * 25.0;
        let r = 35.0 + hash(i, 4) * 80.0;
        let col = palette((i % MAX_COLORS as u32) as u8);
        gfx::glow(vec2(x, y), r, with_alpha(col, 0.05 + 0.05 * hash(i, 5)));
    }
}

// ----- Game screen -----------------------------------------------------------------

pub fn draw_game(g: &Game, best: u32) -> PostFx {
    let t = g.fx.time;
    draw_background(t, sky_of(g));
    let warn = g.warning();
    let shake = if calm() { Vec2::ZERO } else { g.fx.board_offset(warn) };

    // How close the stack is to the line (0 = safe, 1 = one row away).
    let lowest = g
        .grid
        .all_cells()
        .filter(|&(r, c)| g.grid.cells[r][c].occupied())
        .map(|(r, _)| r)
        .max()
        .unwrap_or(0);
    let danger = if g.status == Status::Playing {
        ((lowest as f32 - (DEATH_ROW as f32 - 4.0)) / 3.0).clamp(0.0, 1.0)
    } else {
        0.0
    };

    // Danger line
    let y = death_line_y();
    let line_a = 0.3 + danger * (0.4 + 0.3 * (t * 6.0).sin());
    let mut x = 6.0;
    while x < VW {
        draw_line(x, y, x + 12.0, y, 2.5, Color::new(1.0, 0.35, 0.35, line_a));
        x += 22.0;
    }

    // Board: shadows first so they never fall on top of other bubbles.
    for (r, c) in g.grid.all_cells() {
        if g.grid.cells[r][c].occupied() {
            gfx::shadow(g.grid.cell_pos(r, c) + g.fx.offset[r][c] + shake + vec2(3.0, 7.0), R * 1.25, 0.7);
        }
    }
    for (r, c) in g.grid.all_cells() {
        let cell = g.grid.cells[r][c];
        if cell.occupied() {
            draw_cell(g.grid.cell_pos(r, c) + g.fx.offset[r][c] + shake, cell, R, 1.0);
        }
    }

    // Aim guide and landing ghost
    if g.status == Status::Playing && (if touch_mode() { g.aiming } else { g.shot.is_none() }) {
        let col = ammo_color(g.current);
        let n = g.aim_path.len().max(1) as f32;
        for (i, p) in g.aim_path.iter().enumerate() {
            let k = i as f32 / n;
            let a = 0.55 * (1.0 - 0.6 * k);
            let wave = 1.0 + 0.35 * ((t * 8.0 - i as f32 * 0.5).sin()).max(0.0);
            gfx::dot(*p, 2.3 * wave, Color::new(1.0, 1.0, 1.0, a));
        }
        // Ring the bubbles this shot would pop.
        for &(r, c) in &g.targets {
            let p = g.grid.cell_pos(r, c) + g.fx.offset[r][c] + shake;
            let pulse = 0.5 + 0.5 * (t * 6.0).sin();
            gfx::glow(p, R * 1.5, Color::new(1.0, 1.0, 1.0, 0.12 + 0.12 * pulse));
            draw_circle_lines(p.x, p.y, R - 1.5, 2.0, Color::new(1.0, 1.0, 1.0, 0.5 + 0.35 * pulse));
        }
        // The new colour on those that paint pots would splash.
        for &(r, c, k) in &g.splashed {
            let p = g.grid.cell_pos(r, c) + g.fx.offset[r][c] + shake;
            draw_circle(p.x, p.y, R * 0.46, Color::new(1.0, 1.0, 1.0, 0.9));
            draw_circle(p.x, p.y, R * 0.34, palette(k));
            draw_symbol(p, k, R * 0.5, 1.0);
        }
        // A small arrow on those that would fall with them.
        for &(r, c) in &g.falling {
            let p = g.grid.cell_pos(r, c) + g.fx.offset[r][c] + shake + vec2(0.0, (t * 6.0).sin() * 1.5);
            draw_circle(p.x, p.y, R * 0.42, Color::new(0.05, 0.07, 0.12, 0.45));
            let w = Color::new(1.0, 1.0, 1.0, 0.9);
            draw_triangle(p + vec2(-5.0, -2.5), p + vec2(5.0, -2.5), p + vec2(0.0, 5.0), w);
        }
        if let Some((r, c)) = g.preview {
            let p = g.grid.cell_pos(r, c) + shake;
            let pulse = 0.5 + 0.5 * (t * 6.0).sin();
            gfx::glow(p, R * 1.8, with_alpha(col, 0.25 + 0.15 * pulse));
            draw_circle(p.x, p.y, R - 2.0, with_alpha(col, 0.18));
            draw_circle_lines(p.x, p.y, R - 2.0, 2.5, with_alpha(col, 0.6 + 0.3 * pulse));
            if g.current == Ammo::Bomb {
                draw_circle_lines(p.x, p.y, BOMB_RADIUS, 2.0, Color::new(1.0, 0.6, 0.2, 0.3 + 0.2 * pulse));
            }
        }
    }

    draw_particles(g, shake);

    // Shot in flight: trail, glow, ball.
    if let Some(s) = &g.shot {
        let col = ammo_color(s.ammo);
        let n = s.trail.len() as f32;
        for (i, p) in s.trail.iter().enumerate() {
            let k = (i as f32 + 1.0) / (n + 1.0);
            draw_circle(p.x, p.y, R * (0.25 + 0.55 * k), with_alpha(col, 0.22 * k));
        }
        gfx::glow(s.pos, R * 2.4, with_alpha(col, 0.45));
        draw_ammo(s.pos, s.ammo, R, t);
    }

    draw_cannon(g);
    draw_hud(g, best, warn);

    for p in &g.fx.popups {
        let a = (p.life * 2.5).min(1.0);
        if p.big {
            gfx::glow(p.pos + vec2(0.0, -p.size * 0.35), p.size * 3.2, with_alpha(p.color, 0.18 * a));
        }
        // Kept on the screen when it belongs to a bubble at the side.
        let half = ui::text_width(&p.text, p.size) / 2.0 + 6.0;
        let x = p.pos.x.max(half).min(VW - half);
        ui::text_shadowed(&p.text, x, p.pos.y, p.size, p.scale(), with_alpha(p.color, a));
    }

    draw_tip(g);

    if touch_mode() {
        draw_touch_controls(g);
    } else if let Some(what) = special_help(g) {
        ui::text_centered(what, VW / 2.0, VH - 10.0, 13.0, with_alpha(ACCENT, 0.85));
    } else {
        ui::text_centered(
            if g.mode == Mode::Relaxed {
                "Click/Up shoot   Arrows/wheel aim   Space swap   Z undo   Esc pause"
            } else {
                "Click/Up shoot   Arrows/wheel aim   Space swap   Esc pause"
            },
            VW / 2.0,
            VH - 10.0,
            12.0,
            Color::new(1.0, 1.0, 1.0, 0.35),
        );
    }

    if calm() {
        return PostFx { danger, ..Default::default() };
    }
    PostFx {
        shock_pos: g.fx.shock_pos,
        shock_t: g.fx.shock_t,
        wobble: g.fx.wobble,
        danger,
        flash: g.fx.flash,
    }
}

/// What there is to know before the first shot.
fn tip(g: &Game) -> &str {
    match (&g.level, g.mode) {
        (Some(level), _) => &level.tip,
        (_, Mode::Rush) => "The clock starts with your first shot. Clear eight or more at once for three more seconds.",
        (_, Mode::Relaxed) => "No new rows and no way to lose. You can take back your last shot.",
        _ => "",
    }
}

/// The tip, on a card between the board and the cannon until the first shot.
fn draw_tip(g: &Game) {
    let tip = tip(g);
    if tip.is_empty() || g.shots > 0 || g.status != Status::Playing {
        return;
    }
    let a = (g.fx.time * 3.0).clamp(0.0, 1.0);
    let lines = ui::wrap(tip, 16.0, 330.0);
    let h = lines.len() as f32 * 22.0 + 22.0;
    let card = Rect::new(55.0, death_line_y() - 22.0 - h, VW - 110.0, h);
    ui::rounded_rect(card, 14.0, with_alpha(PANEL, 0.85 * a));
    for (n, line) in lines.iter().enumerate() {
        ui::text_centered(line, VW / 2.0, card.y + 27.0 + n as f32 * 22.0, 16.0, Color::new(1.0, 1.0, 1.0, 0.9 * a));
    }
}

/// What the loaded special bubble does.
fn special_help(g: &Game) -> Option<&'static str> {
    match g.current {
        _ if g.shot.is_some() || g.status != Status::Playing => None,
        Ammo::Color(_) => None,
        Ammo::Bomb => Some("Bomb: blasts everything inside the circle, stones too"),
        Ammo::Rainbow => Some("Rainbow: turns into the colour that pops the most"),
        Ammo::Paint(_) => Some("Paint: recolours the group it hits"),
    }
}

/// The pause button and a short hint, on a phone.
fn draw_touch_controls(g: &Game) {
    let r = pause_button();
    ui::rounded_rect(r, 12.0, Color::new(1.0, 1.0, 1.0, 0.09));
    let c = r.center();
    for dx in [-6.0, 6.0] {
        ui::rounded_rect(Rect::new(c.x + dx - 3.0, c.y - 10.0, 6.0, 20.0), 2.0, Color::new(1.0, 1.0, 1.0, 0.75));
    }
    if g.status != Status::Playing {
        return;
    }
    let y = (shooter_pos().y + 82.0).min(layout().bottom - 8.0);
    if g.cancelling {
        ui::text_centered("Lift now to cancel", VW / 2.0, y, 16.0, ACCENT);
    } else if g.shots < 2 {
        ui::text_centered("Slide to aim, lift to shoot", VW / 2.0, y, 16.0, Color::new(1.0, 1.0, 1.0, 0.6));
    } else if let Some(what) = special_help(g) {
        ui::text_centered(what, VW / 2.0, y, 13.0, with_alpha(ACCENT, 0.85));
    }
}

fn draw_particles(g: &Game, shake: Vec2) {
    for p in &g.fx.particles {
        let k = p.progress();
        match p.kind {
            Kind::Spark => {
                let a = 1.0 - k;
                gfx::dot(p.pos, 1.2 + 2.3 * a, with_alpha(p.tint, a));
            }
            Kind::Shard => {
                let a = if k < 0.6 { 1.0 } else { (1.0 - k) / 0.4 };
                let s = p.size * (1.0 - 0.4 * k);
                draw_poly(p.pos.x, p.pos.y, 3, s, p.rot, with_alpha(p.tint, a));
                draw_poly(p.pos.x, p.pos.y, 3, s * 0.45, p.rot, Color::new(1.0, 1.0, 1.0, 0.5 * a));
            }
            Kind::Ring => {
                let radius = p.size * (1.0 + 1.1 * k.sqrt());
                draw_circle_lines(p.pos.x, p.pos.y, radius, 1.0 + 3.0 * (1.0 - k), with_alpha(p.tint, 0.85 * (1.0 - k)));
            }
            Kind::Flash => {
                gfx::glow(p.pos, R * 1.8 * p.size, with_alpha(p.tint, 0.9 * (1.0 - k)));
            }
            Kind::Bolt => {
                // Redrawn with new corners a few times, so it flickers.
                let frame = if calm() { 0 } else { (k * 5.0) as u32 } + p.rot as u32 * 8;
                let y = |i: u32| p.pos.y + if i.is_multiple_of(12) { 0.0 } else { (hash(i, frame) - 0.5) * 26.0 };
                for (width, a) in [(9.0, 0.25), (3.5, 0.95)] {
                    for i in 0..12u32 {
                        let x = |i: u32| i as f32 * VW / 12.0;
                        draw_line(x(i), y(i), x(i + 1), y(i + 1), width * (1.0 - 0.6 * k), with_alpha(p.tint, a * (1.0 - k)));
                    }
                }
            }
            Kind::Fall => {
                if p.delay > 0.0 {
                    draw_cell(p.pos + shake, p.look, R, 1.0);
                } else {
                    let w = (p.age() * 22.0 + p.rot).sin() * 0.12;
                    let fade = ((layout().view.bottom() - p.pos.y) / 120.0).clamp(0.0, 1.0);
                    draw_cell_squash(p.pos, p.look, R, fade, vec2(1.0 + w, 1.0 - w));
                }
            }
            Kind::Pop => {
                if p.delay > 0.0 {
                    draw_cell(p.pos + shake, p.look, R, 1.0);
                } else {
                    // Brief swell and brighten just before the burst.
                    draw_cell(p.pos + shake, p.look, R * (1.0 + 0.18 * k), 1.0);
                    gfx::glow(p.pos + shake, R * 1.4, Color::new(1.0, 1.0, 1.0, 0.6 * k));
                }
            }
        }
    }
}

fn barrel(start: Vec2, angle: f32, len: f32, width: f32, color: Color) {
    draw_rectangle_ex(start.x, start.y, len, width, DrawRectangleParams {
        offset: vec2(0.0, 0.5),
        rotation: angle,
        color,
    });
}

fn draw_cannon(g: &Game) {
    let t = g.fx.time;
    let s = shooter_pos();
    let dir = g.aim_dir();
    let angle = dir.y.atan2(dir.x);
    let perp = vec2(-dir.y, dir.x);
    let start = s - dir * (g.fx.recoil * 9.0);
    let len = 66.0;

    gfx::shadow(s + vec2(5.0, 12.0), R + 30.0, 0.8);
    // Barrel: dark casing, lighter core, a highlight stripe, and a muzzle ring.
    barrel(start, angle, len, 22.0, Color::new(0.13, 0.16, 0.24, 1.0));
    barrel(start, angle, len - 2.0, 15.0, Color::new(0.42, 0.5, 0.66, 1.0));
    barrel(start + perp * -3.5, angle, len - 6.0, 3.5, Color::new(1.0, 1.0, 1.0, 0.28));
    let tip = start + dir * len;
    draw_circle(tip.x, tip.y, 12.5, Color::new(0.13, 0.16, 0.24, 1.0));
    draw_circle(tip.x, tip.y, 9.0, Color::new(0.5, 0.58, 0.74, 1.0));
    if g.fx.muzzle > 0.0 {
        let m = g.fx.muzzle;
        gfx::glow(tip, 34.0 + 20.0 * m, Color::new(1.0, 0.92, 0.7, m));
    }
    // Turret body with a socket for the loaded bubble.
    gfx::ball(s, R + 16.0, Color::new(0.33, 0.39, 0.54, 1.0), 1.0, Vec2::ONE);
    draw_circle(s.x, s.y, R + 3.0, Color::new(0.07, 0.09, 0.14, 0.9));
    if g.shot.is_none() && g.status == Status::Playing {
        draw_ammo(s, g.current, R, t);
    }

    // Next bubble on a little pedestal.
    let n = next_pos();
    gfx::shadow(n + vec2(2.0, 6.0), R * 1.2, 0.6);
    draw_circle(n.x, n.y, R * 0.72 + 5.0, Color::new(0.1, 0.12, 0.19, 0.95));
    draw_circle_lines(n.x, n.y, R * 0.72 + 5.0, 1.5, Color::new(1.0, 1.0, 1.0, 0.12));
    draw_ammo(n, g.next, R * 0.72, t);
    if touch_mode() {
        ui::text_centered("Tap to swap", n.x, n.y + 38.0, 13.0, Color::new(1.0, 1.0, 1.0, 0.5));
    }
    ui::text_centered("Next", n.x, n.y - 27.0, 15.0, Color::new(1.0, 1.0, 1.0, 0.7));

    let special = match g.current {
        Ammo::Bomb => Some("Bomb"),
        Ammo::Rainbow => Some("Rainbow"),
        Ammo::Paint(_) => Some("Paint"),
        Ammo::Color(_) => None,
    };
    if let (Some(name), true) = (special, g.shot.is_none()) {
        let bob = (t * 4.0).sin() * 2.0;
        // Above the shots-left counter, on levels that have one.
        let y = if g.shots_left.is_some() { s.y - 22.0 } else { s.y + 8.0 };
        ui::text_shadowed(name, s.x + 108.0, y + bob, 20.0, 1.0, ACCENT);
    }
}

fn draw_hud(g: &Game, best: u32, warn: bool) {
    let t = g.fx.time;
    let above = -layout().view.y; // behind a phone's status bar
    draw_rectangle(0.0, -above, VW, TOP + above, Color::new(0.03, 0.04, 0.08, 0.7));
    for i in 0..6 {
        draw_rectangle(0.0, TOP + i as f32 * 2.0, VW, 2.0, Color::new(0.0, 0.0, 0.0, 0.12 * (1.0 - i as f32 / 6.0)));
    }
    draw_line(0.0, TOP, VW, TOP, 1.5, Color::new(1.0, 1.0, 1.0, 0.1));

    // Left: score, best, combo.
    let score = ui::grouped(g.score);
    let sw = ui::text_width(&score, 30.0);
    ui::text_shadowed(&score, 14.0 + sw / 2.0, 32.0, 30.0, 1.0, WHITE);
    let line = match g.mode {
        Mode::Relaxed => String::new(),
        _ if best == 0 => String::new(),
        // Stars are about the fewest shots.
        Mode::Level(_) | Mode::Daily(_) => format!("Best {best} shot{}", if best == 1 { "" } else { "s" }),
        _ => format!("Best {}", ui::grouped(best.max(g.score))),
    };
    if !line.is_empty() {
        ui::text(&line, 15.0, 49.0, 13.0, Color::new(1.0, 1.0, 1.0, 0.5));
    }
    if g.streak > 0 && g.status == Status::Playing {
        let pulse = 1.0 + 0.06 * (t * 7.0).sin();
        let txt = format!("x{}", g.next_multiplier());
        ui::text_shadowed(&txt, 22.0 + sw + ui::text_width(&txt, 16.0) / 2.0, 30.0, 16.0, pulse, ACCENT);
    }

    // Centre: level name and goal.
    let (label, goal) = match g.mode {
        Mode::Endless => {
            // What changes next, as long as something still does.
            let next = ENDLESS_STEPS.iter().find(|s| s.0 > g.score);
            let text = next.map(|&(score, step)| format!("{} at {}", step.name(), ui::grouped(score)));
            ("Endless".to_string(), text.unwrap_or_default())
        }
        Mode::Relaxed => ("Relaxed".to_string(), String::new()),
        Mode::Rush => {
            let left = g.time_left.unwrap_or(0.0).ceil() as u32;
            ("Rush".to_string(), format!("{}:{:02}", left / 60, left % 60))
        }
        Mode::Level(_) | Mode::Daily(_) => {
            let name = match (&g.level, g.mode) {
                (Some(l), Mode::Level(i)) => format!("{}  {}", levels::label(i), l.name),
                // Without the date, which would run into a long score.
                (Some(l), _) => l.name.split("  -  ").next().unwrap_or_default().to_string(),
                _ => String::new(),
            };
            let goal = match g.goal {
                Goal::Clear => "Clear the board".to_string(),
                Goal::Stars => format!("Free the stars  {} / {}", g.stars_freed, g.stars_total),
                Goal::Score(n) => format!("Score {} / {}", ui::grouped(g.score.min(n)), ui::grouped(n)),
            };
            (name, goal)
        }
    };
    ui::text_centered(&label, VW / 2.0, 23.0, 16.0, Color::new(1.0, 1.0, 1.0, 0.8));
    if g.mode == Mode::Rush {
        // The clock is what matters here: large, and red for the last seconds.
        let hurry = g.time_left.is_some_and(|t| t <= 10.0);
        ui::text_shadowed(&goal, VW / 2.0, 47.0, 25.0, 1.0, if hurry { Color::new(1.0, 0.4, 0.35, 1.0) } else { ACCENT });
    } else if !goal.is_empty() {
        if g.goal == Goal::Stars {
            let w = ui::text_width(&goal, 14.0);
            draw_star(vec2(VW / 2.0 - w / 2.0 - 10.0, 40.0), 7.0, ACCENT, 0.0);
        }
        ui::text_centered(&goal, VW / 2.0, 45.0, 14.0, ACCENT);
    }

    // Right: what drops the next row (misses or timer).
    let flash = warn && (t * 8.0).sin() > 0.0;
    let col = if warn {
        if flash { Color::new(1.0, 0.25, 0.25, 1.0) } else { Color::new(1.0, 0.55, 0.55, 1.0) }
    } else {
        Color::new(0.85, 0.9, 1.0, 1.0)
    };
    let caption = if warn { col } else { Color::new(1.0, 1.0, 1.0, 0.5) };
    if g.drop_every > 0.0 {
        let left = (g.drop_every - g.drop_clock).max(0.0);
        ui::text_right(&format!("Row drop in {:.0}s", left.ceil()), VW - 14.0, 21.0, 13.0, caption);
        let bar = Rect::new(VW - 104.0, 33.0, 90.0, 8.0);
        ui::rounded_rect(bar, 4.0, Color::new(1.0, 1.0, 1.0, 0.12));
        let k = (left / g.drop_every).clamp(0.0, 1.0);
        if k > 0.02 {
            ui::rounded_rect(Rect::new(bar.x, bar.y, bar.w * k, bar.h), 4.0, col);
        }
    } else if g.misses_per_row > 0 {
        let left = g.misses_per_row.saturating_sub(g.misses);
        ui::text_right("New row in", VW - 14.0, 21.0, 13.0, caption);
        for i in 0..g.misses_per_row {
            let p = vec2(VW - 20.0 - i as f32 * 13.0, 38.0);
            if i < left {
                if warn {
                    gfx::glow(p, 12.0, with_alpha(col, 0.5));
                }
                gfx::ball(p, 5.0, col, 1.0, Vec2::ONE);
            } else {
                draw_circle_lines(p.x, p.y, 4.5, 1.2, Color::new(1.0, 1.0, 1.0, 0.2));
            }
        }
    }

    if g.can_undo() {
        let r = undo_button();
        ui::rounded_rect(r, 12.0, Color::new(1.0, 1.0, 1.0, 0.09));
        ui::text_centered("Undo", r.center().x, r.center().y + 6.0, 17.0, Color::new(1.0, 1.0, 1.0, 0.8));
    }

    // The stars a level would earn now, and the shots before one is lost.
    if let (Some(level), Status::Playing) = (&g.level, g.status) {
        let p = vec2(48.0, shooter_pos().y + 8.0);
        // The shot about to be fired counts, so this is the best still possible.
        let best = level.rating(g.shots + 1);
        for s in 0..3u8 {
            let on = s < best;
            let c = if on { ACCENT } else { Color::new(1.0, 1.0, 1.0, 0.15) };
            draw_star(p + vec2((s as f32 - 1.0) * 19.0, 0.0), 8.5, c, 0.0);
        }
        let dim = Color::new(1.0, 1.0, 1.0, 0.55);
        match level.shots_before_star_lost(g.shots + 1).map(|n| n + 1) {
            Some(1) => ui::text_centered("last shot", p.x, p.y + 25.0, 12.0, Color::new(1.0, 0.6, 0.4, 0.95)),
            Some(n) => ui::text_centered(&format!("within {n} shots"), p.x, p.y + 25.0, 12.0, dim),
            None => {}
        }
    }

    // Shots left, beside the cannon.
    if let Some(n) = g.shots_left {
        let p = vec2(shooter_pos().x + 112.0, shooter_pos().y + 22.0);
        let low = n <= 3;
        let c = if low && (t * 6.0).sin() > 0.0 { Color::new(1.0, 0.35, 0.3, 1.0) } else { WHITE };
        ui::text_shadowed(&n.to_string(), p.x, p.y, 30.0, 1.0, c);
        ui::text_centered("shots left", p.x, p.y + 17.0, 12.0, Color::new(1.0, 1.0, 1.0, 0.55));
    }
}

/// Covers a new screen while it fades in: `left` goes from 1 to 0.
pub fn fade_in(left: f32) {
    dim(left.clamp(0.0, 1.0));
}

fn dim(alpha: f32) {
    let v = layout().view;
    draw_rectangle(v.x, v.y, v.w, v.h, Color::new(0.01, 0.015, 0.04, alpha));
}

/// Draws and handles 720-high content part-way down whatever room a taller
/// screen has to spare (`share` 0 = top, 0.5 = middle).
fn placed<T>(share: f32, input: &Input, content: impl FnOnce(&Input) -> T) -> T {
    let dy = ((layout().bottom - VH) * share).max(0.0).round();
    if dy == 0.0 {
        return content(input);
    }
    gfx::shift(dy);
    let result = content(&input.shifted(dy));
    gfx::shift(0.0);
    result
}

pub enum EndAction {
    Next,
    /// Go on without having beaten the level.
    Skip,
    /// Put the daily challenge's result on the clipboard.
    Copy,
    Retry,
    Menu,
}

/// `short` says how close the game came to the best one.
/// `can_skip` offers the next level after a loss; `copied` is whether the
/// result was just copied.
pub fn end_overlay(g: &Game, new_best: bool, short: Option<String>, can_skip: bool, copied: bool, input: &Input) -> Option<EndAction> {
    let age = g.end_timer - END_SCREEN_DELAY;
    let fade = (age * 4.0).clamp(0.0, 1.0);
    dim(0.6 * fade);
    if finished_world(g) && !calm() {
        bubble_rain(age);
    }
    placed(0.5, input, |input| end_panel(g, new_best, short, can_skip, copied, age, fade, input))
}

/// Just won the last level of a world.
fn finished_world(g: &Game) -> bool {
    let Mode::Level(i) = g.mode else { return false };
    g.status == Status::Won && levels::worlds().iter().any(|w| w.first + w.count == i + 1)
}

/// Bubbles of every colour raining down once, behind the end screen.
fn bubble_rain(age: f32) {
    let v = layout().view;
    for i in 0..70 {
        let r = 6.0 + hash(i, 1) * 9.0;
        // Bigger ones fall faster, as if they were closer.
        let y = v.y - r - hash(i, 2) * 700.0 + age.max(0.0) * (150.0 + r * 14.0);
        if y > v.y - r && y < v.y + v.h + r {
            let x = hash(i, 3) * VW + (age * 2.0 + i as f32).sin() * 8.0;
            draw_bubble(vec2(x, y), palette((i % MAX_COLORS as u32) as u8), r, 0.9);
        }
    }
}

/// How close a lost level came.
fn left_to_do(g: &Game) -> String {
    let (n, what) = match g.goal {
        Goal::Clear => (g.grid.colored(), "bubble"),
        Goal::Stars => (g.stars_left(), "star"),
        Goal::Score(target) => return format!("{} points short", ui::grouped(target.saturating_sub(g.score))),
    };
    format!("{n} {what}{} left", if n == 1 { "" } else { "s" })
}

#[allow(clippy::too_many_arguments)]
fn end_panel(g: &Game, new_best: bool, short: Option<String>, can_skip: bool, copied: bool, age: f32, fade: f32, input: &Input) -> Option<EndAction> {
    let slide = (1.0 - fade).powi(3) * 40.0;
    let won = g.status == Status::Won;
    let rated = won && g.level.is_some();
    let extra = if rated { 46.0 } else { 0.0 };
    let shots_line = 20.0;
    let panel = Rect::new(50.0, 190.0 + slide, VW - 100.0, 330.0 + extra + shots_line);
    ui::card(panel, 18.0, PANEL);

    let last_level = matches!(g.mode, Mode::Level(i) if i + 1 == levels::all().len());
    let (title, color) = match (g.status, g.mode, g.loss) {
        (Status::Won, _, _) if last_level => ("All levels beaten!", ACCENT),
        (Status::Won, Mode::Daily(_), _) => ("Daily done!", ACCENT),
        _ if finished_world(g) => ("World complete!", ACCENT),
        (Status::Won, _, _) => ("Level complete!", ACCENT),
        (_, Mode::Endless, _) => ("Game over", WHITE),
        (_, _, Some(crate::game::Loss::Time)) => ("Time's up!", ACCENT),
        (_, _, Some(crate::game::Loss::Shots)) => ("Out of shots!", WHITE),
        _ => ("Out of room!", WHITE),
    };
    let pop = 1.0 - (-age * 10.0).exp() * (age * 20.0).cos() * 0.5;
    let mut y = 252.0 + slide;
    ui::text_shadowed(title, VW / 2.0, y, 36.0, pop, color);
    if rated {
        // Stars pop in one after another.
        let s = |i: usize| {
            let a = (age - 0.25 - i as f32 * 0.22).max(0.0);
            if a <= 0.0 { 0.0 } else { 1.0 - (-a * 12.0).exp() * (a * 22.0).cos() }
        };
        let shown = (0..3).filter(|&i| s(i) > 0.0 && (i as u8) < g.rating).count() as u8;
        draw_rating(vec2(VW / 2.0, y + 40.0), 17.0, shown, [s(0).max(1.0e-3), s(1).max(1.0e-3), s(2).max(1.0e-3)]);
        y += extra;
    }
    ui::text_shadowed(&format!("Score {}", ui::grouped(g.score)), VW / 2.0, y + 50.0, 28.0, 1.0, WHITE);
    {
        let par = g.level.as_ref().map_or(0, |l| l.par);
        let s = if g.shots == 1 { "" } else { "s" };
        let text = if let (false, Some(_)) = (won, &g.level) {
            left_to_do(g)
        } else if !rated {
            format!("{} shot{s}  -  {} bubbles cleared", g.shots, g.tally.popped + g.tally.dropped)
        } else if g.rating < 3 { format!("{} shots  -  3 stars takes {par}", g.shots) } else { format!("{} shot{s}", g.shots) };
        ui::text_centered(&text, VW / 2.0, y + 73.0, 15.0, Color::new(1.0, 1.0, 1.0, 0.65));
        y += shots_line;
    }
    if new_best {
        let shine = 0.8 + 0.2 * (g.end_timer * 6.0).sin();
        gfx::glow(vec2(VW / 2.0, y + 76.0), 70.0, with_alpha(ACCENT, 0.25));
        ui::text_shadowed("New best!", VW / 2.0, y + 83.0, 21.0, shine.max(0.9), ACCENT);
    } else if let Some(text) = short {
        ui::text_centered(&text, VW / 2.0, y + 83.0, 17.0, ACCENT);
    }

    let b1 = Rect::new(VW / 2.0 - 120.0, y + 112.0, 240.0, 50.0);
    let b2 = Rect::new(VW / 2.0 - 120.0, y + 176.0, 240.0, 50.0);
    // Not straight away, in case Enter was still being used to shoot.
    let enter = age > 0.5 && ui::enter_pressed(input);
    let won_more = won && !last_level && matches!(g.mode, Mode::Level(_));
    if won_more {
        if ui::button(b1, "Next level", 22.0, input, true) || enter {
            return Some(EndAction::Next);
        }
    } else if ui::button(b1, if won || g.mode == Mode::Rush { "Play again" } else { "Try again" }, 22.0, input, true) || enter {
        return Some(EndAction::Retry);
    }
    // Menu shares its row with another go after a win, with Skip, or with Copy.
    let mut menu = b2;
    let skip = can_skip && !won && !last_level;
    let daily = won && matches!(g.mode, Mode::Daily(_));
    let shared = won_more || skip || daily;
    if shared {
        menu.w = (b2.w - 10.0) / 2.0;
        let other = Rect::new(b2.x + menu.w + 10.0, b2.y, menu.w, b2.h);
        let (label, does) = if skip {
            ("Skip level", EndAction::Skip)
        } else if daily {
            (if copied { "Copied!" } else { "Copy result" }, EndAction::Copy)
        } else {
            ("Replay", EndAction::Retry)
        };
        if ui::button(other, label, 18.0, input, true) {
            return Some(does);
        }
    }
    if ui::button(menu, "Menu", if shared { 18.0 } else { 22.0 }, input, true) {
        return Some(EndAction::Menu);
    }
    None
}

pub enum PauseAction {
    Resume,
    Restart,
    Menu,
    Settings,
}

#[derive(Clone, Copy)]
pub enum Setting {
    Music { louder: bool },
    Sound { louder: bool },
    Symbols,
    Calm,
    Simple,
    Updates,
}

pub enum SettingsAction {
    Change(Setting),
    CheckForUpdate,
    Close,
}

/// The settings, on a card over the menu or the pause screen.
pub fn settings_overlay(save: &SaveData, input: &Input) -> Option<SettingsAction> {
    dim(0.6);
    placed(0.5, input, |input| settings_panel(save, input))
}

fn settings_panel(save: &SaveData, input: &Input) -> Option<SettingsAction> {
    let updates = update::available();
    let more = if updates { 60.0 } else { 0.0 };
    let top = 140.0;
    let panel = Rect::new(50.0, top, VW - 100.0, 478.0 + more);
    ui::card(panel, 18.0, PANEL);
    ui::text_shadowed("Settings", VW / 2.0, top + 56.0, 36.0, 1.0, WHITE);
    let (left, right) = (panel.x + 24.0, panel.right() - 24.0);
    let mut action = None;

    // Volume: quieter and louder buttons with the steps between them.
    let volume = |label: &str, y: f32, on: bool, level: u8| {
        ui::text(label, left, y + 28.0, 19.0, WHITE);
        let level = if on { level } else { 0 };
        let less = Rect::new(right - 212.0, y, 44.0, 44.0);
        let more = Rect::new(right - 44.0, y, 44.0, 44.0);
        for i in 0..VOLUME_STEPS {
            let h = 10.0 + i as f32 * 4.5;
            let c = if i < level { ACCENT } else { Color::new(1.0, 1.0, 1.0, 0.15) };
            ui::rounded_rect(Rect::new(less.right() + 15.0 + i as f32 * 20.0, y + 37.0 - h, 13.0, h), 3.0, c);
        }
        let quieter = ui::button(less, "-", 24.0, input, level > 0);
        let louder = ui::button(more, "+", 24.0, input, level < VOLUME_STEPS);
        (quieter || louder).then_some(louder)
    };
    if let Some(louder) = volume("Music", top + 86.0, save.music, save.music_level) {
        action = Some(Setting::Music { louder });
    }
    if let Some(louder) = volume("Sound", top + 144.0, !save.muted, save.sound_level) {
        action = Some(Setting::Sound { louder });
    }

    let toggle = |label: &str, note: &str, y: f32, on: bool| {
        ui::text(label, left, y + 19.0, 19.0, WHITE);
        ui::text(note, left, y + 37.0, 12.5, Color::new(1.0, 1.0, 1.0, 0.5));
        ui::button(Rect::new(right - 80.0, y, 80.0, 44.0), if on { "On" } else { "Off" }, 18.0, input, true)
    };
    if toggle("Colour symbols", "A shape on every colour", top + 204.0, save.symbols) {
        action = Some(Setting::Symbols);
    }
    if toggle("Calm effects", "No shaking or flashing", top + 264.0, save.calm) {
        action = Some(Setting::Calm);
    }
    if toggle("Simple graphics", "Faster on older devices", top + 324.0, save.simple) {
        action = Some(Setting::Simple);
    }
    let mut done = Rect::new(VW / 2.0 - 90.0, top + 394.0 + more, 180.0, 48.0);
    if updates {
        let state = update::state();
        let note = match &state {
            State::Unknown => "New versions, from GitHub".to_string(),
            State::Checking => "Checking...".to_string(),
            State::Current => "You have the latest version".to_string(),
            State::Failed => "Couldn't get it. Try again later".to_string(),
            State::Downloading(v) => format!("Downloading {v}..."),
            State::Installing(v) => format!("Installing {v}..."),
            State::Ready(v) | State::ByHand(v) => format!("{v} is waiting on the main menu"),
        };
        if toggle("Automatic updates", &note, top + 384.0, save.updates) {
            action = Some(Setting::Updates);
        }
        let half = (right - left - 10.0) / 2.0;
        let check = Rect::new(left, done.y, half, done.h);
        done = Rect::new(check.right() + 10.0, done.y, half, done.h);
        let can_check = matches!(state, State::Unknown | State::Current | State::Failed);
        if ui::button(check, "Check now", 19.0, input, can_check) {
            return Some(SettingsAction::CheckForUpdate);
        }
    }
    let version = format!("Version {}", update::version());
    ui::text_centered(&version, VW / 2.0, panel.bottom() - 14.0, 13.0, Color::new(1.0, 1.0, 1.0, 0.5));
    if ui::button(done, "Done", 22.0, input, true) {
        return Some(SettingsAction::Close);
    }
    action.map(SettingsAction::Change)
}

pub fn pause_overlay(input: &Input) -> Option<PauseAction> {
    dim(0.6);
    placed(0.5, input, pause_panel)
}

fn pause_panel(input: &Input) -> Option<PauseAction> {
    let panel = Rect::new(70.0, 184.0, VW - 140.0, 372.0);
    ui::card(panel, 18.0, PANEL);
    ui::text_shadowed("Paused", VW / 2.0, 239.0, 38.0, 1.0, WHITE);
    let how = if touch_mode() { "Your game is waiting for you." } else { "Mouse released. Esc or Resume to continue." };
    ui::text_centered(how, VW / 2.0, 268.0, 13.0, Color::new(1.0, 1.0, 1.0, 0.55));
    let b1 = Rect::new(VW / 2.0 - 110.0, 292.0, 220.0, 50.0);
    let b2 = Rect::new(VW / 2.0 - 110.0, 354.0, 220.0, 50.0);
    let b3 = Rect::new(VW / 2.0 - 110.0, 416.0, 220.0, 50.0);
    if ui::button(b1, "Resume", 22.0, input, true) || ui::enter_pressed(input) {
        return Some(PauseAction::Resume);
    }
    if ui::button(b2, "Restart", 22.0, input, true) {
        return Some(PauseAction::Restart);
    }
    if ui::button(b3, "Quit to menu", 22.0, input, true) {
        return Some(PauseAction::Menu);
    }
    if ui::button(Rect::new(VW / 2.0 - 110.0, 478.0, 220.0, 50.0), "Settings", 22.0, input, true) {
        return Some(PauseAction::Settings);
    }
    None
}

// ----- Menus ---------------------------------------------------------------------

/// Unfinished games waiting to be continued.
pub struct Unfinished {
    /// The score of the Endless game.
    pub endless: Option<u32>,
    pub relaxed: bool,
    pub rush: bool,
    pub level: Option<usize>,
    /// Today's daily challenge.
    pub daily: bool,
}

pub enum MenuAction {
    Update,
    Endless,
    Relaxed,
    Rush,
    Levels,
    Daily,
    Records,
    Help,
    Settings,
    Quit,
}

pub fn menu(save: &SaveData, waiting: &Unfinished, input: &Input) -> Option<MenuAction> {
    let t = get_time() as f32;
    draw_background(t, SKY);

    // A bobbing bubble ceiling for decoration, starting above the top edge on
    // a phone so it also fills in behind the status bar.
    let up = if layout().view.y < 0.0 { 2.0 * ROW_H } else { 0.0 };
    // As many rows as fit above the title, which moves down on a tall phone.
    let title_top = 184.0 + (layout().bottom - VH).max(0.0) * 0.4;
    let fit = ((title_top - 24.0 + up - 2.0 * R) / ROW_H).floor() as usize + 1;
    let rows = fit.min(if up > 0.0 { 7 } else { 4 });
    let pos = |r: usize, c: usize| {
        vec2(
            R + c as f32 * 2.0 * R + if r % 2 == 1 { R } else { 0.0 },
            24.0 - up + R + r as f32 * ROW_H + (t * 1.6 + c as f32 * 0.5 + r as f32).sin() * 2.5,
        )
    };
    let len = |r: usize| if r % 2 == 1 { COLS - 1 } else { COLS };
    for r in 0..rows {
        for c in 0..len(r) {
            gfx::shadow(pos(r, c) + vec2(3.0, 7.0), R * 1.25, 0.6);
        }
    }
    for r in 0..rows {
        for c in 0..len(r) {
            let k = ((r * 5 + c * 3 + c / 4) % MAX_COLORS) as u8;
            draw_cell(pos(r, c), Cell::Color(k), R, if r + 1 == rows { 0.55 } else { 1.0 });
        }
    }

    placed(0.4, input, |input| menu_buttons(save, waiting, t, input))
}

fn menu_buttons(save: &SaveData, waiting: &Unfinished, t: f32, input: &Input) -> Option<MenuAction> {
    let bob = (t * 1.8).sin() * 3.0;
    gfx::glow(vec2(VW / 2.0, 216.0 + bob), 190.0, Color::new(0.45, 0.6, 1.0, 0.16));
    ui::text_shadowed("Bubble Shooter", VW / 2.0, 233.0 + bob, 54.0, 1.0, WHITE);
    ui::text_centered("Match three. Drop the rest.", VW / 2.0, 262.0, 17.0, Color::new(1.0, 1.0, 1.0, 0.6));

    let w = 260.0;
    let x = VW / 2.0 - w / 2.0;
    let sub = Color::new(1.0, 1.0, 1.0, 0.5);
    let mut action = None;
    let half = (w - 10.0) / 2.0;
    let right = x + half + 10.0;
    if ui::button(Rect::new(x, 282.0, half, 50.0), "Endless", 22.0, input, true) {
        action = Some(MenuAction::Endless);
    }
    if ui::button(Rect::new(right, 282.0, half, 50.0), "Relaxed", 22.0, input, true) {
        action = Some(MenuAction::Relaxed);
    }
    let (endless, color) = match waiting.endless {
        Some(score) => (format!("Continue: {}", ui::grouped(score)), with_alpha(ACCENT, 0.8)),
        None if save.endless_best == 0 => ("How far?".to_string(), sub),
        None => (format!("Best {}", ui::grouped(save.endless_best)), sub),
    };
    ui::text_centered(&endless, x + half / 2.0, 349.0, 14.0, color);
    let (relaxed, color) = if waiting.relaxed { ("Continue", with_alpha(ACCENT, 0.8)) } else { ("No pressure", sub) };
    ui::text_centered(relaxed, right + half / 2.0, 349.0, 14.0, color);
    if ui::button(Rect::new(x, 358.0, w, 50.0), "Levels", 24.0, input, true) {
        action = Some(MenuAction::Levels);
    }
    let total_stars: u32 = save.level_stars.iter().map(|&s| s as u32).sum();
    ui::text_centered(
        &format!("{} of {} unlocked  -  {} / {} stars", save.unlocked, levels::all().len(), total_stars, levels::all().len() * 3),
        VW / 2.0,
        425.0,
        14.0,
        sub,
    );
    let today = daily::today();
    let done = save.daily_day == today;
    if ui::button(Rect::new(x, 434.0, half, 50.0), "Daily", 22.0, input, true) {
        action = Some(MenuAction::Daily);
    }
    let note = if waiting.daily {
        "Continue".to_string()
    } else if done {
        format!("Done! Next in {} h", daily::hours_left())
    } else if save.streak(today) > 1 {
        format!("{}-day streak", save.streak(today))
    } else {
        "New every day".to_string()
    };
    ui::text_centered(&note, x + half / 2.0, 501.0, 14.0, if done || waiting.daily { with_alpha(ACCENT, 0.8) } else { sub });
    if ui::button(Rect::new(right, 434.0, half, 50.0), "Rush", 22.0, input, true) {
        action = Some(MenuAction::Rush);
    }
    let (note, color) = match (waiting.rush, save.rush_best) {
        (true, _) => ("Continue".to_string(), with_alpha(ACCENT, 0.8)),
        (_, 0) => ("Beat the clock".to_string(), sub),
        (_, best) => (format!("Best {}", ui::grouped(best)), sub),
    };
    ui::text_centered(&note, right + half / 2.0, 501.0, 14.0, color);
    let third = (w - 16.0) / 3.0;
    let small = |i: usize| Rect::new(x + i as f32 * (third + 8.0), 524.0, third, 46.0);
    if ui::button(small(0), "Settings", 15.0, input, true) {
        action = Some(MenuAction::Settings);
    }
    if ui::button(small(1), "Records", 15.0, input, true) {
        action = Some(MenuAction::Records);
    }
    if ui::button(small(2), "Help", 15.0, input, true) {
        action = Some(MenuAction::Help);
    }
    // Phone apps don't have Quit: Back or Home leaves.
    if !touch_mode() && ui::button(Rect::new(x, 582.0, w, 46.0), "Quit", 20.0, input, true) {
        action = Some(MenuAction::Quit);
    }
    // Last, so that it appearing doesn't move the keyboard to another button.
    let label = match update::state() {
        State::Ready(v) if touch_mode() => Some(format!("Install version {v}")),
        State::Ready(v) => Some(format!("Restart to get version {v}")),
        State::Installing(v) => Some(format!("Installing {v}...")),
        State::ByHand(v) => Some(format!("Download version {v}")),
        _ => None,
    };
    if let Some(label) = label {
        let r = Rect::new(x, if touch_mode() { 590.0 } else { 640.0 }, w, 42.0);
        gfx::glow(r.center(), 150.0, with_alpha(ACCENT, 0.12 + 0.05 * (t * 2.5).sin()));
        let ready = !matches!(update::state(), State::Installing(_));
        if ui::button(r, &label, 17.0, input, ready) {
            action = Some(MenuAction::Update);
        }
    }
    ui::text_centered(&format!("Version {}", update::version()), VW / 2.0, 706.0, 13.0, Color::new(1.0, 1.0, 1.0, 0.4));
    action
}

pub enum RecordsAction {
    Awards,
    Back,
}

/// Best results and lifetime totals.
pub fn records(save: &SaveData, input: &Input) -> Option<RecordsAction> {
    draw_background(get_time() as f32, SKY);
    placed(0.4, input, |input| records_page(save, input))
}

fn records_page(save: &SaveData, input: &Input) -> Option<RecordsAction> {
    let count = levels::all().len();
    let beaten = save.level_stars.iter().filter(|&&s| s > 0).count();
    let stars: u32 = save.level_stars.iter().map(|&s| s as u32).sum();
    let days = |n: u32| if n == 1 { "1 day".to_string() } else { format!("{n} days") };
    let t = save.totals;
    let best = [
        ("Endless best", ui::grouped(save.endless_best)),
        ("Rush best", ui::grouped(save.rush_best)),
        ("Levels beaten", format!("{beaten} / {count}")),
        ("Stars", format!("{stars} / {}", count * 3)),
        ("Daily streak", days(save.streak(daily::today()))),
        ("Longest daily streak", days(save.longest_streak)),
        ("Biggest single shot", format!("{} bubbles", t.biggest)),
        ("Most hits in a row", t.streak.to_string()),
    ];
    let totals = [
        ("Games", ui::grouped(t.games)),
        ("Shots", ui::grouped(t.shots)),
        ("Bubbles popped", ui::grouped(t.popped)),
        ("Bubbles dropped", ui::grouped(t.dropped)),
    ];

    ui::text_shadowed("Records", VW / 2.0, 78.0, 38.0, 1.0, WHITE);
    let mut y = 108.0;
    for rows in [&best[..], &totals[..]] {
        let h = rows.len() as f32 * 36.0 + 20.0;
        ui::card(Rect::new(60.0, y, VW - 120.0, h), 16.0, with_alpha(PANEL, 0.9));
        for (i, (label, value)) in rows.iter().enumerate() {
            let line = y + 34.0 + i as f32 * 36.0;
            ui::text(label, 82.0, line, 17.0, Color::new(1.0, 1.0, 1.0, 0.65));
            ui::text_right(value, VW - 82.0, line, 19.0, WHITE);
        }
        y += h + 16.0;
    }
    let count = awards::earned(save).iter().filter(|&&e| e).count();
    let label = format!("Awards {count} / {}", awards::ALL.len());
    if ui::button(Rect::new(60.0, 626.0, 205.0, 48.0), &label, 20.0, input, true) {
        return Some(RecordsAction::Awards);
    }
    ui::button(Rect::new(275.0, 626.0, 145.0, 48.0), "Back", 20.0, input, true).then_some(RecordsAction::Back)
}

pub enum WeekAction {
    Play(u32),
    Back,
}

/// The latest daily challenges, today's first, with the stars earned.
pub fn week(save: &SaveData, input: &Input) -> Option<WeekAction> {
    draw_background(get_time() as f32, Color::new(0.2, 0.14, 0.23, 1.0));
    placed(0.4, input, |input| week_page(save, input))
}

fn week_page(save: &SaveData, input: &Input) -> Option<WeekAction> {
    let today = daily::today();
    ui::text_shadowed("Daily challenge", VW / 2.0, 70.0, 36.0, 1.0, WHITE);
    let note = format!("Next one in {} h. Catching up keeps your streak going.", daily::hours_left());
    ui::text_centered(&note, VW / 2.0, 98.0, 14.0, Color::new(1.0, 1.0, 1.0, 0.6));
    let mut action = None;
    for i in 0..DAILY_WEEK {
        let day = today - i;
        let row = Rect::new(50.0, 120.0 + i as f32 * 68.0, VW - 100.0, 58.0);
        if ui::button(row, "", 18.0, input, true) {
            action = Some(WeekAction::Play(day));
        }
        ui::text(&daily::title(day), row.x + 20.0, row.y + 35.0, 17.0, if i == 0 { ACCENT } else { WHITE });
        let stars = save.daily_stars_on(day);
        draw_rating(vec2(row.right() - 48.0, row.y + 31.0), 9.0, stars.unwrap_or(0), [1.0; 3]);
    }
    if ui::button(Rect::new(VW / 2.0 - 90.0, 612.0, 180.0, 48.0), "Back", 22.0, input, true) {
        action = Some(WeekAction::Back);
    }
    action
}

/// How to play: every special bubble and what it does. Returns true when Back
/// is pressed.
pub fn help(input: &Input) -> bool {
    draw_background(get_time() as f32, SKY);
    placed(0.4, input, help_page)
}

fn help_page(input: &Input) -> bool {
    let t = get_time() as f32;
    // The chameleon goes round a few colours, like it does on a board.
    let turn = (t * 0.7) as u32;
    let board = [
        (Cell::Star, "Star", "Can't be matched. Cut it loose to free it."),
        (Cell::Ice(1), "Ice", "Pop something next to it to thaw it."),
        (Cell::Bomb, "Board bomb", "Goes off when something next to it is destroyed."),
        (Cell::Chameleon((turn % 4) as u8, ((turn + 1) % 4) as u8), "Chameleon", "Changes after every shot. The dots show what's next."),
        (Cell::Clock(2, 9 - (turn % 9) as u8), "Clock", "Counts down with every shot, then turns to stone."),
        (Cell::Pot((turn / 2 % 6) as u8), "Paint pot", "Splashes its neighbours with its colour when it pops."),
        (Cell::Bolt, "Lightning", "Clears its whole row when something next to it goes."),
        (Cell::Stone, "Stone", "Can't be matched. Cut it loose or blast it."),
    ];
    let shots = [
        (Ammo::Bomb, "Bomb", "Blasts everything close by, stones too."),
        (Ammo::Rainbow, "Rainbow", "Becomes the colour that pops the most."),
        (Ammo::Paint(4), "Paint", "Turns the group it hits into its own colour."),
    ];
    const ROW: f32 = 39.0;
    let line = |y: f32, name: &str, what: &str| {
        ui::text(name, 96.0, y - 3.0, 16.0, WHITE);
        ui::text(what, 96.0, y + 15.0, 13.0, Color::new(1.0, 1.0, 1.0, 0.62));
    };
    let card = |y: f32, rows: usize, title: &str| {
        ui::card(Rect::new(28.0, y, VW - 56.0, 38.0 + rows as f32 * ROW), 16.0, with_alpha(PANEL, 0.9));
        ui::text(title, 46.0, y + 26.0, 15.0, ACCENT);
    };

    ui::text_shadowed("How to play", VW / 2.0, 56.0, 34.0, 1.0, WHITE);
    ui::text_centered("Match three or more of a colour. Whatever hangs loose falls.", VW / 2.0, 82.0, 14.0, Color::new(1.0, 1.0, 1.0, 0.65));
    card(96.0, board.len(), "On the board");
    for (i, (cell, name, what)) in board.into_iter().enumerate() {
        let y = 152.0 + i as f32 * ROW;
        draw_cell(vec2(66.0, y), cell, 17.0, 1.0);
        line(y, name, what);
    }
    card(454.0, shots.len(), "To shoot: clear 8 or more at once to earn one");
    for (i, (ammo, name, what)) in shots.into_iter().enumerate() {
        let y = 508.0 + i as f32 * ROW;
        draw_ammo(vec2(66.0, y), ammo, 17.0, t);
        line(y, name, what);
    }
    ui::button(Rect::new(VW / 2.0 - 90.0, 634.0, 180.0, 48.0), "Back", 22.0, input, true)
}

/// Every award, with how far along the missing ones are. Returns true when
/// Back is pressed.
pub fn awards(save: &SaveData, input: &Input) -> bool {
    draw_background(get_time() as f32, SKY);
    placed(0.4, input, |input| awards_page(save, input))
}

fn awards_page(save: &SaveData, input: &Input) -> bool {
    ui::text_shadowed("Awards", VW / 2.0, 72.0, 38.0, 1.0, WHITE);
    let (w, h) = (212.0, 68.0);
    for (i, award) in awards::ALL.iter().enumerate() {
        let card = Rect::new(22.0 + (i % 2) as f32 * (w + 12.0), 98.0 + (i / 2) as f32 * (h + 7.0), w, h);
        let done = award.earned(save);
        ui::card(card, 14.0, if done { Color::new(0.24, 0.31, 0.52, 1.0) } else { Color::new(0.1, 0.12, 0.18, 0.9) });
        draw_star(vec2(card.x + 26.0, card.y + 32.0), 14.0, if done { ACCENT } else { Color::new(1.0, 1.0, 1.0, 0.13) }, 0.0);
        let x = card.x + 50.0;
        ui::text(award.name, x, card.y + 26.0, 17.0, if done { WHITE } else { Color::new(1.0, 1.0, 1.0, 0.7) });
        ui::text(award.how, x, card.y + 44.0, 13.0, Color::new(1.0, 1.0, 1.0, 0.55));
        if !done {
            let progress = award.progress(save);
            let bar = Rect::new(x, card.y + 52.0, 72.0, 7.0);
            ui::rounded_rect(bar, 3.5, Color::new(1.0, 1.0, 1.0, 0.12));
            let k = progress as f32 / award.goal as f32;
            if k > 0.04 {
                ui::rounded_rect(Rect::new(bar.x, bar.y, bar.w * k, bar.h), 3.5, ACCENT);
            }
            ui::text(&format!("{} / {}", ui::grouped(progress), ui::grouped(award.goal)), bar.right() + 7.0, bar.y + 8.0, 11.0, Color::new(1.0, 1.0, 1.0, 0.5));
        }
    }
    ui::button(Rect::new(VW / 2.0 - 90.0, 636.0, 180.0, 48.0), "Back", 22.0, input, true)
}

/// A banner that slides in from the top for a new award. `age` goes from 0 to 1.
pub fn award_banner(award: &Award, age: f32) {
    let shown = (age * 10.0).min((1.0 - age) * 10.0).clamp(0.0, 1.0);
    let y = 8.0 - (1.0 - shown).powi(2) * 90.0;
    let card = Rect::new(80.0, y, VW - 160.0, 66.0);
    ui::card(card, 16.0, Color::new(0.24, 0.31, 0.52, 1.0));
    gfx::glow(vec2(card.x + 38.0, y + 33.0), 34.0, with_alpha(ACCENT, 0.35));
    draw_star(vec2(card.x + 38.0, y + 34.0), 18.0, ACCENT, 0.0);
    ui::text(&format!("Award: {}", award.name), card.x + 70.0, y + 30.0, 18.0, WHITE);
    ui::text(award.how, card.x + 70.0, y + 50.0, 14.0, Color::new(1.0, 1.0, 1.0, 0.65));
}

pub enum LevelAction {
    Play(usize),
    Page(usize),
    Back,
}

/// One page per world: ten level tiles with their stars, plus page arrows.
/// Worlds not reached yet can be looked at too.
pub fn level_select(save: &SaveData, waiting: &Unfinished, page: usize, input: &Input) -> Option<LevelAction> {
    draw_background(get_time() as f32, world_sky(page));
    placed(0.4, input, |input| level_page(save, waiting, page, input))
}

fn level_page(save: &SaveData, waiting: &Unfinished, page: usize, input: &Input) -> Option<LevelAction> {
    let worlds = levels::worlds();
    let world = &worlds[page];
    let all = levels::all();

    let earned: u32 = (world.first..world.first + world.count).map(|i| save.level_stars[i] as u32).sum();
    ui::text_centered(&format!("World {} of {}", page + 1, worlds.len()), VW / 2.0, 40.0, 14.0, Color::new(1.0, 1.0, 1.0, 0.5));
    ui::text_shadowed(&world.name, VW / 2.0, 78.0, 38.0, 1.0, WHITE);
    ui::text_centered(&world.blurb, VW / 2.0, 102.0, 15.0, Color::new(1.0, 1.0, 1.0, 0.6));
    if world.first < save.unlocked {
        draw_star(vec2(VW / 2.0 - 34.0, 121.0), 8.0, ACCENT, 0.0);
        ui::text(&format!("{} / {}", earned, world.count * 3), VW / 2.0 - 20.0, 127.0, 15.0, ACCENT);
    } else {
        let text = format!("Beat {} to get here", levels::label(world.first - 1));
        ui::text_centered(&text, VW / 2.0, 127.0, 15.0, ACCENT);
    }

    let (w, h, gap) = (130.0, 96.0, 20.0);
    let x0 = (VW - (3.0 * w + 2.0 * gap)) / 2.0;
    let mut action = None;
    for j in 0..world.count {
        let i = world.first + j;
        let level = &all[i];
        let (col, row) = (j % 3, j / 3);
        let mut x = x0 + col as f32 * (w + gap);
        if j == world.count - 1 && world.count % 3 == 1 {
            x = (VW - w) / 2.0; // centre a lone last tile
        }
        let open = i < save.unlocked;
        let rect = Rect::new(x, 145.0 + row as f32 * (h + 12.0), w, h);
        let (hover, pressed) = if open { ui::clickable(rect, input) } else { (false, false) };
        let lift = if hover { -3.0 } else { 0.0 };
        let r = Rect::new(rect.x, rect.y + lift, w, h);
        let bg = match (open, hover) {
            (false, _) => Color::new(0.1, 0.12, 0.18, 0.9),
            (true, true) => Color::new(0.36, 0.47, 0.78, 1.0),
            (true, false) => Color::new(0.22, 0.29, 0.48, 1.0),
        };
        ui::card(r, 14.0, bg);
        let cx = r.x + w / 2.0;
        let fg = if open { WHITE } else { Color::new(1.0, 1.0, 1.0, 0.28) };
        ui::text_shadowed(&levels::label(i), cx, r.y + 34.0, 26.0, 1.0, fg);
        ui::text_centered(&level.name, cx, r.y + 54.0, 13.0, with_alpha(fg, 0.85));
        if waiting.level == Some(i) {
            ui::text_centered("Continue", cx, r.y + 81.0, 15.0, ACCENT);
        } else if open {
            draw_rating(vec2(cx, r.y + 76.0), 8.0, save.level_stars[i], [1.0; 3]);
        } else {
            ui::text_centered("Locked", cx, r.y + 80.0, 12.0, Color::new(1.0, 1.0, 1.0, 0.28));
        }
        if pressed {
            action = Some(LevelAction::Play(i));
        }
    }

    // Page arrows
    let y = 600.0;
    if page > 0 && ui::button(Rect::new(30.0, y, 70.0, 48.0), "<", 26.0, input, true) {
        action = Some(LevelAction::Page(page - 1));
    }
    let more = page + 1 < worlds.len();
    if more && ui::button(Rect::new(VW - 100.0, y, 70.0, 48.0), ">", 26.0, input, true) {
        action = Some(LevelAction::Page(page + 1));
    }
    if ui::button(Rect::new(VW / 2.0 - 90.0, y, 180.0, 48.0), "Back", 22.0, input, true) {
        action = Some(LevelAction::Back);
    }
    if (is_key_pressed(KeyCode::Left) || input.swipe() > 0) && page > 0 {
        action = Some(LevelAction::Page(page - 1));
    }
    if (is_key_pressed(KeyCode::Right) || input.swipe() < 0) && more {
        action = Some(LevelAction::Page(page + 1));
    }
    action
}
