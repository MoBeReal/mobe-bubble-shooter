//! Layout constants and tuning knobs. Most "feel" changes start here.

use macroquad::prelude::*;

// ----- Layout (virtual pixels; the window scales this to fit) -----------------

pub const R: f32 = 20.0; // bubble radius
pub const COLS: usize = 12; // bubbles in an unshifted row (shifted rows hold COLS - 1)
pub const ROWS: usize = 16; // grid capacity
pub const DEATH_ROW: usize = 14; // a bubble in this row (or below) ends the game
pub const ROW_H: f32 = 34.641; // R * sqrt(3): vertical distance between hex rows
pub const TOP: f32 = 56.0; // space reserved for the score bar
pub const VW: f32 = COLS as f32 * 2.0 * R; // virtual width (480)
pub const VH: f32 = 720.0; // virtual height
pub const SHOOTER_Y: f32 = 650.0;

// ----- Feel ------------------------------------------------------------------

pub const SHOT_SPEED: f32 = 1150.0; // pixels per second
/// A shot sticks when its centre comes within this fraction of a bubble's
/// diameter of another bubble. Lower = easier to thread shots through gaps.
pub const HIT_FACTOR: f32 = 0.8;
pub const MIN_ANGLE: f32 = 0.12; // radians; keeps the shooter from firing sideways
pub const KEY_AIM_SPEED: f32 = 1.4; // radians per second with the arrow keys
pub const KEY_AIM_FINE: f32 = 0.3; // ... while holding Shift
pub const WHEEL_AIM_STEP: f32 = 0.5 * std::f32::consts::PI / 180.0; // half a degree per notch
pub const SPRING_K: f32 = 700.0; // stiffness of the snap / wobble springs
pub const SPRING_DAMP: f32 = 22.0; // damping (lower = bouncier)
pub const POP_STAGGER: f32 = 0.035; // seconds between bubbles in a pop cascade
pub const POP_TIME: f32 = 0.07; // brief swell before a bubble bursts
pub const GRAVITY: f32 = 1500.0;
pub const END_SCREEN_DELAY: f32 = 0.9; // let the last animations play first

// ----- Rules -----------------------------------------------------------------

pub const MAX_COLORS: usize = 6;
pub const BOMB_RADIUS: f32 = 2.0 * R * 2.05; // about two rings of neighbours
/// Board bombs clear their immediate neighbours.
pub const BOARD_BOMB_RADIUS: f32 = 2.0 * R * 1.6;
/// Clearing this many bubbles with one shot earns a special bubble.
pub const SPECIAL_THRESHOLD: usize = 8;
/// Small chance that any dealt bubble is a special.
pub const SPECIAL_CHANCE: f32 = 0.03;
pub const CLEAR_BONUS: u32 = 1000;

// ----- Colours ---------------------------------------------------------------

pub const OUTER_BG: Color = Color::new(0.04, 0.05, 0.09, 1.0);
pub const BG: Color = Color::new(0.086, 0.11, 0.176, 1.0);
pub const PANEL: Color = Color::new(0.13, 0.16, 0.25, 1.0);
pub const ACCENT: Color = Color::new(1.0, 0.82, 0.3, 1.0);
pub const STONE: Color = Color::new(0.6, 0.62, 0.67, 1.0);

pub fn palette(i: u8) -> Color {
    match i {
        // Slightly brighter than flat colours, because the sprite shading darkens them.
        0 => Color::from_rgba(255, 84, 84, 255),   // R red
        1 => Color::from_rgba(64, 226, 128, 255),  // G green
        2 => Color::from_rgba(66, 168, 255, 255),  // B blue
        3 => Color::from_rgba(255, 220, 64, 255),  // Y yellow
        4 => Color::from_rgba(182, 104, 236, 255), // P purple
        _ => Color::from_rgba(255, 148, 50, 255),  // O orange
    }
}

pub fn shooter_pos() -> Vec2 {
    vec2(VW / 2.0, SHOOTER_Y)
}

/// Bottom edge of the last safe row.
pub fn death_line_y() -> f32 {
    TOP + R + (DEATH_ROW - 1) as f32 * ROW_H + R
}

pub fn rnd(n: usize) -> usize {
    macroquad::rand::gen_range(0, n.max(1) as i32) as usize
}

pub fn chance(p: f32) -> bool {
    macroquad::rand::gen_range(0.0f32, 1.0) < p
}
