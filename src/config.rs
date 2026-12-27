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
pub const VH: f32 = 720.0; // smallest virtual height, and the height on a computer
pub const SHOOTER_Y: f32 = 650.0;

/// True on a phone: touch controls and a layout that fills a tall screen.
/// In debug builds, setting MOBE_PHONE=1 tries it on a computer with the mouse
/// standing in for a finger.
pub fn touch_mode() -> bool {
    use std::sync::OnceLock;
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        cfg!(target_os = "android") || (cfg!(debug_assertions) && std::env::var_os("MOBE_PHONE").is_some())
    })
}

/// How the virtual screen maps onto the real one. The board always sits at the
/// same virtual coordinates; a tall phone adds room below it, and strips above
/// and below that sit behind the status and navigation bars.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// Everything that is drawn, including behind the system bars.
    pub view: Rect,
    /// Bottom of the area that is clear of the system bars (the top is 0).
    pub bottom: f32,
    pub shooter_y: f32,
    /// Real pixels per virtual pixel.
    pub scale: f32,
    /// Left edge of the virtual screen, in real pixels.
    pub left: f32,
    /// Top edge of `view`, in real pixels.
    pub top: f32,
}

impl Layout {
    /// The fixed 480x720 layout, letterboxed.
    pub fn desktop(sw: f32, sh: f32) -> Self {
        let scale = (sw / VW).min(sh / VH);
        Layout {
            view: Rect::new(0.0, 0.0, VW, VH),
            bottom: VH,
            shooter_y: SHOOTER_Y,
            scale,
            left: (sw - VW * scale) / 2.0,
            top: (sh - VH * scale) / 2.0,
        }
    }

    /// Fills a phone screen. `inset_top` and `inset_bottom` are the heights of
    /// the status and navigation bars in real pixels.
    pub fn phone(sw: f32, sh: f32, inset_top: f32, inset_bottom: f32) -> Self {
        let usable = (sh - inset_top - inset_bottom).max(1.0);
        let scale = (sw / VW).min(usable / VH);
        let bottom = usable / scale;
        Layout {
            view: Rect::new(0.0, -inset_top / scale, VW, sh / scale),
            bottom,
            // Low enough to reach with a thumb, not so low that shots crawl.
            shooter_y: (bottom - 95.0).min(790.0),
            scale,
            left: (sw - VW * scale) / 2.0,
            top: 0.0,
        }
    }

    pub fn to_virtual(self, p: Vec2) -> Vec2 {
        vec2((p.x - self.left) / self.scale, (p.y - self.top) / self.scale + self.view.y)
    }
}

thread_local! {
    static LAYOUT: std::cell::Cell<Layout> = std::cell::Cell::new(Layout::desktop(VW, VH));
}

pub fn set_layout(l: Layout) {
    LAYOUT.with(|c| c.set(l));
}

pub fn layout() -> Layout {
    LAYOUT.with(|c| c.get())
}

// ----- Feel ------------------------------------------------------------------

/// Seconds. Below ten frames a second the game slows down instead of jumping.
pub const LONGEST_FRAME: f32 = 0.1;
/// The springs and particles take a longer frame in steps of this, to stay steady.
pub const EFFECTS_STEP: f32 = 1.0 / 30.0;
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
pub const MUSIC_VOLUME: f32 = 0.4; // sound effects play at 0.8
pub const VOLUME_STEPS: u8 = 5; // in the settings
pub const MUSIC_PAUSED: f32 = 0.35; // share of that on the pause screen
pub const TOUCH_FIRE_WAIT: f32 = 0.35; // how long a lifted shot waits for the last one to land
pub const SCREEN_FADE: f32 = 0.22; // seconds for a new screen to fade in
pub const AWARD_TIME: f32 = 3.5; // how long the banner for a new award stays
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
/// How long a game of Rush lasts, in seconds.
pub const RUSH_TIME: f32 = 120.0;
/// Rush: seconds won by clearing SPECIAL_THRESHOLD bubbles with one shot.
pub const RUSH_BONUS: f32 = 3.0;
/// Shots before a clock bubble turns to stone.
pub const CLOCK_SHOTS: u8 = 9;
/// How many daily challenges stay open to play, today's included.
pub const DAILY_WEEK: u32 = 7;
/// Losing a level this many times in a row offers to skip it.
pub const LOSSES_TO_SKIP: u32 = 3;
/// How Endless changes as the score climbs. Announced when it's reached.
pub const ENDLESS_STEPS: [(u32, Step); 11] = [
    (2_000, Step::Color),
    (3_000, Step::Faster),
    (4_000, Step::Bombs),
    (5_000, Step::Stones),
    (6_000, Step::Color),
    (7_000, Step::Pots),
    (8_000, Step::Faster),
    (10_000, Step::Ice),
    (12_000, Step::Chameleons),
    (15_000, Step::Faster),
    (20_000, Step::Clocks),
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step {
    /// One more colour in new rows.
    Color,
    /// One miss fewer before a new row.
    Faster,
    /// These start turning up in new rows.
    Bombs,
    Stones,
    Ice,
    Chameleons,
    Clocks,
    Pots,
}

impl Step {
    /// What it brings, for the header.
    pub fn name(self) -> &'static str {
        match self {
            Step::Color => "New colour",
            Step::Faster => "Faster rows",
            Step::Bombs => "Bombs",
            Step::Stones => "Stones",
            Step::Ice => "Ice",
            Step::Chameleons => "Chameleons",
            Step::Clocks => "Clocks",
            Step::Pots => "Paint pots",
        }
    }
}

// ----- Colours ---------------------------------------------------------------

pub const OUTER_BG: Color = Color::new(0.04, 0.05, 0.09, 1.0);
pub const BG: Color = Color::new(0.086, 0.11, 0.176, 1.0);
pub const PANEL: Color = Color::new(0.13, 0.16, 0.25, 1.0);
pub const ACCENT: Color = Color::new(1.0, 0.82, 0.3, 1.0);
pub const LIGHTNING: Color = Color::new(0.62, 0.86, 1.0, 1.0);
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
    vec2(VW / 2.0, layout().shooter_y)
}

/// Where the next bubble waits.
pub fn next_pos() -> Vec2 {
    shooter_pos() + vec2(-105.0, 14.0)
}

/// The on-screen pause button (touch mode only).
pub fn pause_button() -> Rect {
    Rect::new(VW - 66.0, shooter_pos().y + 36.0, 54.0, 48.0)
}

/// Relaxed: takes back the last shot. It sits where levels show their stars.
pub fn undo_button() -> Rect {
    Rect::new(12.0, shooter_pos().y - 12.0, 76.0, 42.0)
}

/// Bottom edge of the last safe row.
pub fn death_line_y() -> f32 {
    TOP + R + (DEATH_ROW - 1) as f32 * ROW_H + R
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_desktop_window_keeps_the_classic_layout() {
        let l = Layout::desktop(540.0, 810.0);
        assert_eq!((l.bottom, l.shooter_y, l.scale), (VH, SHOOTER_Y, 1.125));
        assert_eq!(l.to_virtual(vec2(540.0, 810.0)), vec2(VW, VH));
    }

    #[test]
    fn a_galaxy_s24_screen_is_filled_edge_to_edge() {
        let l = Layout::phone(1080.0, 2340.0, 90.0, 48.0);
        assert_eq!(l.left, 0.0);
        assert!((l.view.w * l.scale - 1080.0).abs() < 0.1);
        assert!((l.view.h * l.scale - 2340.0).abs() < 0.1);
        // The score bar starts right under the status bar.
        assert!(l.to_virtual(vec2(0.0, 90.0)).y.abs() < 0.01);
        assert!((l.to_virtual(vec2(0.0, 2340.0 - 48.0)).y - l.bottom).abs() < 0.01);
        assert!(l.shooter_y > death_line_y() + 80.0);
    }

    #[test]
    fn short_and_wide_screens_still_fit_everything() {
        for (w, h) in [(1080.0, 1920.0), (1600.0, 2560.0), (2000.0, 1800.0)] {
            let l = Layout::phone(w, h, 60.0, 120.0);
            assert!(l.bottom >= VH - 0.1, "{w}x{h}: {l:?}");
            assert!(l.left >= -0.1 && l.shooter_y > death_line_y() + 60.0);
        }
    }
}
