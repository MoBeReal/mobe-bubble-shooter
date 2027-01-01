//! macroquad's plain shapes, drawn from the sprite sheet (a white patch on it).
//! They look the same, but shapes and sprites can then go to the graphics chip
//! together. Switching between textures for every spark and ring is what makes
//! a busy moment slow on older devices.

use crate::gfx;
use macroquad::prelude::{vec2, Color, DrawRectangleParams, Vec2};
use std::f32::consts::TAU;

/// A filled shape, given its middle and the points around it.
fn fan(centre: Vec2, rim: impl Iterator<Item = Vec2>, color: Color) {
    let mut points = vec![centre];
    points.extend(rim);
    let last = points.len() as u16 - 1;
    let indices = (1..=last).flat_map(|i| [0, i, if i == last { 1 } else { i + 1 }]).collect();
    gfx::solid(&points, indices, color);
}

/// `rotation` is in degrees.
pub fn draw_poly(x: f32, y: f32, sides: u8, radius: f32, rotation: f32, color: Color) {
    let centre = vec2(x, y);
    let corner = |i| centre + radius * Vec2::from_angle(rotation.to_radians() + i as f32 / sides as f32 * TAU);
    fan(centre, (0..sides).map(corner), color);
}

pub fn draw_circle(x: f32, y: f32, r: f32, color: Color) {
    draw_poly(x, y, 20, r, 0.0, color);
}

/// The line lies just outside `r`.
pub fn draw_circle_lines(x: f32, y: f32, r: f32, thickness: f32, color: Color) {
    const SIDES: u16 = 30;
    let mut points = Vec::with_capacity(2 * SIDES as usize);
    for i in 0..SIDES {
        let out = Vec2::from_angle(i as f32 / SIDES as f32 * TAU);
        points.extend([vec2(x, y) + r * out, vec2(x, y) + (r + thickness) * out]);
    }
    let n = 2 * SIDES;
    let indices = (0..n).step_by(2).flat_map(|i| [i, i + 1, (i + 2) % n, (i + 2) % n, i + 1, (i + 3) % n]).collect();
    gfx::solid(&points, indices, color);
}

pub fn draw_line(x1: f32, y1: f32, x2: f32, y2: f32, thickness: f32, color: Color) {
    let (a, b) = (vec2(x1, y1), vec2(x2, y2));
    let side = (b - a).normalize_or_zero().perp() * thickness / 2.0;
    gfx::solid(&[a + side, a - side, b - side, b + side], vec![0, 1, 2, 0, 2, 3], color);
}

pub fn draw_triangle(a: Vec2, b: Vec2, c: Vec2, color: Color) {
    gfx::solid(&[a, b, c], vec![0, 1, 2], color);
}

pub fn draw_rectangle(x: f32, y: f32, w: f32, h: f32, color: Color) {
    let points = [vec2(x, y), vec2(x + w, y), vec2(x + w, y + h), vec2(x, y + h)];
    gfx::solid(&points, vec![0, 1, 2, 0, 2, 3], color);
}

pub fn draw_rectangle_ex(x: f32, y: f32, w: f32, h: f32, params: DrawRectangleParams) {
    let turn = Vec2::from_angle(params.rotation);
    let corner = |u: f32, v: f32| vec2(x, y) + turn.rotate((vec2(u, v) - params.offset) * vec2(w, h));
    let points = [corner(0.0, 0.0), corner(1.0, 0.0), corner(1.0, 1.0), corner(0.0, 1.0)];
    gfx::solid(&points, vec![0, 1, 2, 0, 2, 3], params.color);
}
