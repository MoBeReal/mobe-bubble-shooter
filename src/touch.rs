//! Touch input: turns raw touches into one tracked finger, and picks the aim
//! to use when it lifts.

use macroquad::prelude::*;

/// The state of the tracked finger this frame, in virtual coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finger {
    pub pos: Vec2,
    /// Where the finger first touched.
    pub start: Vec2,
    pub pressed: bool,
    pub released: bool,
    /// The system took the touch away (a Back swipe, an incoming call...).
    pub cancelled: bool,
}

/// Follows the first finger down and ignores any others until it lifts.
#[derive(Default)]
pub struct Tracker {
    active: Option<(u64, Vec2)>,
    seen: Vec<u64>,
}

impl Tracker {
    /// `touches` holds every touch this frame: id, phase and position.
    pub fn update(&mut self, touches: &[(u64, TouchPhase, Vec2)]) -> Option<Finger> {
        let mut pressed = false;
        if self.active.is_none() {
            // A quick tap can start and end within one frame, so any phase
            // counts as a new finger if its id wasn't there last frame.
            let new = touches.iter().find(|t| {
                t.1 != TouchPhase::Cancelled && (t.1 == TouchPhase::Started || !self.seen.contains(&t.0))
            });
            if let Some(&(id, _, pos)) = new {
                self.active = Some((id, pos));
                pressed = true;
            }
        }
        self.seen = touches
            .iter()
            .filter(|t| !matches!(t.1, TouchPhase::Ended | TouchPhase::Cancelled))
            .map(|t| t.0)
            .collect();

        let (id, start) = self.active?;
        let Some(&(_, phase, pos)) = touches.iter().find(|t| t.0 == id) else {
            // Lost without an "ended": treat it as cancelled.
            self.active = None;
            return Some(Finger { pos: start, start, pressed, released: false, cancelled: true });
        };
        let released = phase == TouchPhase::Ended;
        let cancelled = phase == TouchPhase::Cancelled;
        if released || cancelled {
            self.active = None;
        }
        Some(Finger { pos, start, pressed, released, cancelled })
    }
}

/// A fingertip rolls slightly as it lifts, which would nudge the aim at the
/// worst moment. This remembers recent aims so the shot can use the one from
/// just before the lift.
#[derive(Clone, Default)]
pub struct AimHistory(Vec<(f32, Vec2)>);

const LOOK_BACK: f32 = 0.06; // seconds
const ROLL: f32 = 14.0; // virtual pixels; a bigger move is a deliberate one

impl AimHistory {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn push(&mut self, time: f32, pos: Vec2) {
        self.0.retain(|p| time - p.0 < 0.25);
        self.0.push((time, pos));
    }

    /// The position to shoot at for a finger lifting now at `pos`.
    pub fn settled(&self, time: f32, pos: Vec2) -> Vec2 {
        match self.0.iter().rev().find(|p| time - p.0 >= LOOK_BACK) {
            Some(p) if p.1.distance(pos) < ROLL => p.1,
            _ => pos,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TouchPhase::*;

    const A: Vec2 = vec2(100.0, 300.0);
    const B: Vec2 = vec2(200.0, 300.0);

    #[test]
    fn slide_then_lift() {
        let mut t = Tracker::default();
        assert_eq!(t.update(&[]), None);
        let f = t.update(&[(7, Started, A)]).unwrap();
        assert!(f.pressed && !f.released);
        let f = t.update(&[(7, Moved, B)]).unwrap();
        assert!(!f.pressed && f.pos == B && f.start == A);
        let f = t.update(&[(7, Ended, B)]).unwrap();
        assert!(f.released && !f.cancelled);
        assert_eq!(t.update(&[]), None);
    }

    #[test]
    fn a_tap_within_one_frame_still_counts() {
        let f = Tracker::default().update(&[(0, Ended, A)]).unwrap();
        assert!(f.pressed && f.released);
    }

    #[test]
    fn a_second_finger_is_ignored_even_after_the_first_lifts() {
        let mut t = Tracker::default();
        t.update(&[(0, Started, A)]);
        assert_eq!(t.update(&[(0, Moved, A), (1, Started, B)]).unwrap().pos, A);
        assert!(t.update(&[(0, Ended, A), (1, Moved, B)]).unwrap().released);
        assert_eq!(t.update(&[(1, Moved, B)]), None);
        assert_eq!(t.update(&[(1, Ended, B)]), None);
        assert!(t.update(&[(1, Started, B)]).unwrap().pressed);
    }

    #[test]
    fn a_cancelled_touch_is_not_a_release() {
        let mut t = Tracker::default();
        t.update(&[(0, Started, A)]);
        let f = t.update(&[(0, Cancelled, A)]).unwrap();
        assert!(f.cancelled && !f.released);
        t.update(&[(0, Started, A)]);
        assert!(t.update(&[]).unwrap().cancelled);
    }

    #[test]
    fn lifting_keeps_the_settled_aim_but_not_after_a_flick() {
        let mut h = AimHistory::default();
        for i in 0..20 {
            h.push(i as f32 * 0.01, A);
        }
        assert_eq!(h.settled(0.2, A + vec2(5.0, 6.0)), A);
        assert_eq!(h.settled(0.2, B), B);
        assert_eq!(AimHistory::default().settled(0.0, B), B);
    }
}
