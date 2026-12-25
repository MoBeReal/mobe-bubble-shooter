//! The random numbers behind the rules. Each game has its own, separate from
//! the ones used for effects, so that a daily challenge deals everyone the
//! same bubbles on every computer and phone.

use std::cell::Cell;

#[derive(Clone, Debug)]
pub struct Dice(Cell<u64>);

impl Dice {
    pub fn new(seed: u64) -> Self {
        Dice(Cell::new(seed))
    }

    /// Dice that nobody can predict (or, in tests, that follow `srand`).
    pub fn random() -> Self {
        Dice::new((macroquad::rand::rand() as u64) << 32 | macroquad::rand::rand() as u64)
    }

    /// Where the sequence has got to. `Dice::new` with this carries on from here.
    pub fn state(&self) -> u64 {
        self.0.get()
    }

    /// SplitMix64.
    fn next(&self) -> u64 {
        let s = self.0.get().wrapping_add(0x9E37_79B9_7F4A_7C15);
        self.0.set(s);
        let z = (s ^ (s >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// 0 to n - 1.
    pub fn roll(&self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    pub fn chance(&self, p: f32) -> bool {
        ((self.next() >> 40) as f32) < p * (1u64 << 24) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_rolls_the_same_and_evenly() {
        let (a, b) = (Dice::new(9), Dice::new(9));
        let mut counts = [0; 6];
        for _ in 0..6000 {
            let n = a.roll(6);
            assert_eq!(n, b.roll(6));
            counts[n] += 1;
        }
        assert!(counts.iter().all(|&c| (850..1150).contains(&c)), "{counts:?}");
        assert_eq!(Dice::new(a.state()).roll(1000), a.roll(1000));
        let hits = (0..10_000).filter(|_| a.chance(0.03)).count();
        assert!((200..400).contains(&hits), "{hits}");
    }
}
