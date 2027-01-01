//! Input in virtual coordinates, crisp text in the bundled font, and buttons.

use crate::shapes::draw_triangle;
use crate::touch::Finger;
use macroquad::prelude::*;
use std::cell::{Cell as StdCell, RefCell};

thread_local! {
    static SCALE: StdCell<f32> = const { StdCell::new(1.0) };
    static FONT: RefCell<Option<Font>> = const { RefCell::new(None) };
    /// How many of GLYPH_SIZES have been prepared.
    static PREPARED: StdCell<usize> = const { StdCell::new(0) };
}

/// The heights in pixels that letters are drawn at, to be scaled down a little
/// to the size a text needs. A letter in a new height means sending the whole
/// sheet of letters to the graphics chip again, which an older tablet can't do
/// without a hitch, so there are only a few and they are prepared beforehand.
const GLYPH_SIZES: [u16; 6] = [24, 34, 48, 68, 96, 128];
/// The largest text, in virtual units.
const LARGEST: f32 = 54.0;

/// The place in GLYPH_SIZES for text this many pixels high.
fn glyph_size(pixels: f32) -> usize {
    GLYPH_SIZES.iter().position(|&s| s as f32 >= pixels).unwrap_or(GLYPH_SIZES.len() - 1)
}

/// How many real pixels one virtual unit covers, to pick letters at least as
/// detailed as the screen.
pub fn set_scale(s: f32) {
    SCALE.with(|v| v.set(s.max(0.1)));
    let needed = glyph_size(LARGEST * scale()) + 1;
    let prepared = PREPARED.with(|p| p.get());
    if needed > prepared {
        PREPARED.with(|p| p.set(needed));
        let letters: Vec<char> = (' '..='~').collect();
        with_font(|font| {
            for &size in &GLYPH_SIZES[prepared..needed] {
                font.inspect(|f| f.populate_font_cache(&letters, size));
            }
        });
    }
}

pub fn set_font(font: Font) {
    FONT.with(|f| *f.borrow_mut() = Some(font));
}

fn scale() -> f32 {
    SCALE.with(|v| v.get())
}

fn with_font<R>(f: impl FnOnce(Option<&Font>) -> R) -> R {
    FONT.with(|cell| f(cell.borrow().as_ref()))
}

#[derive(Clone, Copy)]
pub struct Input {
    pub mouse: Vec2,
    /// Where the current press began. With a mouse this is just `mouse`.
    pub press: Vec2,
    /// Left click, or a finger lifting.
    pub left: bool,
    pub right: bool,
    /// The tracked finger, in touch mode.
    pub finger: Option<Finger>,
    /// This screen has the keyboard; false when another covers it.
    pub keys: bool,
}

impl Input {
    /// The pointer is over `r`. A finger must also have started there, so
    /// sliding off a button backs out of pressing it.
    pub fn over(&self, r: Rect) -> bool {
        r.contains(self.mouse) && r.contains(self.press)
    }

    /// A finger that just finished a sideways swipe: -1 to the left, 1 to the
    /// right, 0 for anything else.
    pub fn swipe(&self) -> i32 {
        let Some(f) = self.finger.filter(|f| f.released) else { return 0 };
        let d = f.pos - f.start;
        if d.x.abs() < 60.0 || d.x.abs() < d.y.abs() * 1.5 {
            return 0;
        }
        d.x.signum() as i32
    }

    /// Input that touches nothing, for a screen that is covered by another.
    pub fn nothing(self) -> Self {
        let nowhere = Vec2::splat(-10_000.0);
        Input { mouse: nowhere, press: nowhere, left: false, right: false, finger: None, keys: false }
    }

    /// The same input for content drawn `dy` lower.
    pub fn shifted(mut self, dy: f32) -> Self {
        self.mouse.y -= dy;
        self.press.y -= dy;
        self
    }
}

/// Choosing buttons with the keyboard: Up, Down and Tab move between the
/// buttons in the order they're drawn, and Enter presses the chosen one.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Focus {
    /// The chosen button, counting from the first drawn.
    chosen: Option<usize>,
    /// Buttons drawn so far this frame.
    drawn: usize,
    enter: bool,
}

impl Focus {
    /// The state for a new frame, given which way the keys moved.
    fn next_frame(self, step: i32, enter: bool) -> Focus {
        let count = self.drawn as i32;
        let chosen = match self.chosen {
            _ if count == 0 => None,
            None if step > 0 => Some(0),
            None if step < 0 => Some(count - 1),
            None => None,
            Some(i) => Some((i as i32 + step).rem_euclid(count)),
        };
        Focus { chosen: chosen.map(|i| i as usize), drawn: 0, enter }
    }
}

thread_local! {
    static FOCUS: StdCell<Focus> = const { StdCell::new(Focus { chosen: None, drawn: 0, enter: false }) };
}

/// Call once a frame, before any buttons. Moving the mouse goes back to it.
pub fn begin_keys(mouse_moved: bool) {
    let back = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
    let tab = is_key_pressed(KeyCode::Tab);
    let forward = is_key_pressed(KeyCode::Down) || (tab && !back);
    let backward = is_key_pressed(KeyCode::Up) || (tab && back);
    let focus = FOCUS.with(|f| f.get()).next_frame(forward as i32 - backward as i32, is_key_pressed(KeyCode::Enter));
    FOCUS.with(|f| f.set(if mouse_moved { Focus { chosen: None, ..focus } } else { focus }));
}

/// Forgets the chosen button, for when the screen changes.
pub fn reset_keys() {
    FOCUS.with(|f| f.set(Focus::default()));
}

/// Enter was pressed without a button being chosen: do the obvious thing.
pub fn enter_pressed(input: &Input) -> bool {
    let f = FOCUS.with(|f| f.get());
    input.keys && f.enter && f.chosen.is_none()
}

/// Whether something clickable at `r` is pointed at or chosen, and whether it
/// was just pressed.
pub fn clickable(r: Rect, input: &Input) -> (bool, bool) {
    let mut f = FOCUS.with(|f| f.get());
    let mut chosen = false;
    if input.keys {
        chosen = f.chosen == Some(f.drawn);
        f.drawn += 1;
        FOCUS.with(|c| c.set(f));
    }
    let over = input.over(r);
    (over || chosen, (over && input.left) || (chosen && f.enter))
}

/// The height to draw letters at for text of this size, and the scale to go with it.
fn glyphs(size: f32) -> (u16, f32) {
    let height = GLYPH_SIZES[glyph_size(size * scale())];
    (height, size / height as f32)
}

/// Text with an extra animation scale (1.0 = normal).
pub fn text_ex(s: &str, x: f32, y: f32, size: f32, anim: f32, color: Color) {
    let (font_size, fit) = glyphs(size);
    with_font(|font| {
        draw_text_ex(s, x, y, TextParams {
            font,
            font_size,
            font_scale: anim * fit,
            color,
            ..Default::default()
        })
    });
}

pub fn text(s: &str, x: f32, y: f32, size: f32, color: Color) {
    text_ex(s, x, y, size, 1.0, color);
}

/// 12345 as "12,345".
pub fn grouped(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

pub fn text_width(s: &str, size: f32) -> f32 {
    let (font_size, fit) = glyphs(size);
    with_font(|font| measure_text(s, font, font_size, fit).width)
}

/// Centred text, scaled about its middle by `anim`.
pub fn text_centered_ex(s: &str, cx: f32, y: f32, size: f32, anim: f32, color: Color) {
    let w = text_width(s, size) * anim;
    let y = y + (anim - 1.0) * size * 0.35;
    text_ex(s, cx - w / 2.0, y, size, anim, color);
}

pub fn text_centered(s: &str, cx: f32, y: f32, size: f32, color: Color) {
    text_centered_ex(s, cx, y, size, 1.0, color);
}

/// Centred text with a soft dark drop shadow, for titles and popups.
pub fn text_shadowed(s: &str, cx: f32, y: f32, size: f32, anim: f32, color: Color) {
    let d = (size * 0.06).max(1.5);
    let shadow = Color::new(0.0, 0.0, 0.0, 0.55 * color.a);
    text_centered_ex(s, cx + d, y + d, size, anim, shadow);
    text_centered_ex(s, cx, y, size, anim, color);
}

/// Breaks `s` into lines no wider than `width`.
pub fn wrap(s: &str, size: f32, width: f32) -> Vec<String> {
    wrap_by(s, width, |line| text_width(line, size))
}

fn wrap_by(s: &str, width: f32, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in s.split_whitespace() {
        if let Some(last) = lines.last_mut() {
            let longer = format!("{last} {word}");
            if measure(&longer) <= width {
                *last = longer;
                continue;
            }
        }
        lines.push(word.to_string());
    }
    lines
}

pub fn text_right(s: &str, right: f32, y: f32, size: f32, color: Color) {
    text(s, right - text_width(s, size), y, size, color);
}

/// Filled rounded rectangle built from non-overlapping triangles, so
/// translucent colours stay even (no darker seams or corner spots).
pub fn rounded_rect(r: Rect, radius: f32, color: Color) {
    let rad = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    let centre = vec2(r.x + r.w / 2.0, r.y + r.h / 2.0);
    let corners = [
        (r.x + r.w - rad, r.y + r.h - rad, 0.0f32),
        (r.x + rad, r.y + r.h - rad, 90.0),
        (r.x + rad, r.y + rad, 180.0),
        (r.x + r.w - rad, r.y + rad, 270.0),
    ];
    const SEG: usize = 6;
    let mut pts = Vec::with_capacity(4 * (SEG + 1));
    for (cx, cy, start) in corners {
        for i in 0..=SEG {
            let a = (start + 90.0 * i as f32 / SEG as f32).to_radians();
            pts.push(vec2(cx + rad * a.cos(), cy + rad * a.sin()));
        }
    }
    for i in 0..pts.len() {
        draw_triangle(centre, pts[i], pts[(i + 1) % pts.len()], color);
    }
}

/// A raised card: soft shadow, body, and a faint sheen on the top half.
pub fn card(r: Rect, radius: f32, color: Color) {
    for i in 0..3 {
        let g = 2.0 + i as f32 * 2.0;
        rounded_rect(
            Rect::new(r.x - g * 0.5, r.y + g, r.w + g, r.h + g * 0.5),
            radius + g * 0.5,
            Color::new(0.0, 0.0, 0.0, 0.12),
        );
    }
    rounded_rect(r, radius, color);
    rounded_rect(
        Rect::new(r.x + 2.0, r.y + 2.0, r.w - 4.0, r.h * 0.48),
        (radius - 2.0).max(1.0),
        Color::new(1.0, 1.0, 1.0, 0.04),
    );
}

/// Draws a button and returns true when it is clicked.
pub fn button(r: Rect, label: &str, size: f32, input: &Input, enabled: bool) -> bool {
    // Disabled buttons count too, so that one switching on or off doesn't move
    // the keyboard on to another button.
    let (hover, pressed) = clickable(r, input);
    let bg = if !enabled && hover {
        Color::new(0.21, 0.24, 0.32, 1.0)
    } else if !enabled {
        Color::new(0.16, 0.18, 0.24, 1.0)
    } else if hover {
        Color::new(0.36, 0.47, 0.78, 1.0)
    } else {
        Color::new(0.24, 0.31, 0.52, 1.0)
    };
    let lift = if hover && enabled { -2.0 } else { 0.0 };
    let body = Rect::new(r.x, r.y + lift, r.w, r.h);
    card(body, 12.0, bg);
    let fg = if enabled { WHITE } else { Color::new(1.0, 1.0, 1.0, 0.35) };
    text_shadowed(label, body.x + body.w / 2.0, body.y + body.h / 2.0 + size * 0.36, size, 1.0, fg);
    pressed && enabled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn big_numbers_are_grouped_in_threes() {
        let all = [0, 999, 1000, 48_210, 1_234_567].map(grouped);
        assert_eq!(all, ["0", "999", "1,000", "48,210", "1,234,567"]);
    }

    #[test]
    fn only_long_sideways_moves_are_swipes() {
        let swipe = |x: f32, y: f32, released: bool| {
            let start = vec2(200.0, 300.0);
            let pos = start + vec2(x, y);
            let finger = Some(Finger { pos, start, pressed: false, released, cancelled: false });
            Input { mouse: pos, press: start, left: released, right: false, finger, keys: true }.swipe()
        };
        assert_eq!((swipe(-120.0, 20.0, true), swipe(120.0, -20.0, true)), (-1, 1));
        assert_eq!((swipe(30.0, 0.0, true), swipe(100.0, 100.0, true), swipe(120.0, 0.0, false)), (0, 0, 0));
    }

    #[test]
    fn keys_go_round_the_buttons() {
        let at = |chosen, drawn| Focus { chosen, drawn, enter: false };
        assert_eq!(at(None, 3).next_frame(1, false).chosen, Some(0));
        assert_eq!(at(None, 3).next_frame(-1, false).chosen, Some(2));
        assert_eq!(at(Some(2), 3).next_frame(1, false).chosen, Some(0));
        assert_eq!(at(Some(1), 3).next_frame(0, true), Focus { chosen: Some(1), drawn: 0, enter: true });
        assert_eq!(at(Some(5), 3).next_frame(0, false).chosen, Some(2));
        assert_eq!(at(Some(1), 0).next_frame(1, false).chosen, None);
    }

    #[test]
    fn text_wraps_between_words_only() {
        let wrap = |s: &str, w: f32| wrap_by(s, w, |l| l.len() as f32);
        assert_eq!(wrap("one two three", 7.0), ["one two", "three"]);
        assert_eq!(wrap("extraordinary one", 5.0), ["extraordinary", "one"]);
        assert!(wrap("", 5.0).is_empty());
    }
}
