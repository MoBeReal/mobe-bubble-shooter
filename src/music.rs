//! The background music: two original tunes written for this game and
//! synthesized when it starts, on their own threads. Plucked arpeggios, a soft
//! pad and bass, a bell melody and, by day, a light shaker, about 80 to 90
//! seconds each.
//!
//! To change a tune, edit `DAY` or `NIGHT`. To use a recording instead, return
//! its bytes from `wav`: an .ogg or .wav file both work.

use std::f32::consts::TAU;

const SR: usize = 44100;
/// The sound library puts a sliver of audio in the wrong place when it loops,
/// so the piece starts and ends in silence, where that can't be heard.
const SILENCE: f32 = 0.25;
/// Time for the last notes to fade away.
const RING_OUT: f32 = 4.5;

// ----- The tunes ---------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tune {
    /// Bright: the menu, the first worlds, the daily challenge and Endless.
    Day,
    /// Slower and quieter: Relaxed and the later worlds.
    Night,
}

impl Tune {
    pub const ALL: [Tune; 2] = [Tune::Day, Tune::Night];

    fn piece(self) -> &'static Piece {
        match self {
            Tune::Day => &DAY,
            Tune::Night => &NIGHT,
        }
    }
}

struct Piece {
    bpm: f32,
    /// One chord and one bar of melody for each bar. Sections are 8 bars.
    chords: &'static [Chord],
    melody: &'static [Bar],
    /// Which notes of the chord the arpeggio plays, on each half beat.
    arpeggio: [usize; 8],
    /// The same for the third section.
    arpeggio_turned: [usize; 8],
    shaker: bool,
}

impl Piece {
    fn beat(&self) -> f32 {
        60.0 / self.bpm
    }
}

const DAY: Piece = Piece {
    bpm: 92.0,
    chords: &DAY_CHORDS,
    melody: &DAY_MELODY,
    arpeggio: [0, 1, 2, 3, 2, 3, 1, 2],
    arpeggio_turned: [3, 1, 2, 0, 3, 1, 2, 1],
    shaker: true,
};

const NIGHT: Piece = Piece {
    bpm: 76.0,
    chords: &NIGHT_CHORDS,
    melody: &NIGHT_MELODY,
    arpeggio: [0, 2, 1, 3, 1, 2, 0, 2],
    arpeggio_turned: [0, 2, 3, 2, 1, 2, 3, 1],
    shaker: false,
};

/// Bass note and the four notes above it, as MIDI numbers (60 = middle C).
type Chord = (u8, [u8; 4]);
const C: Chord = (36, [60, 64, 67, 71]);
const AM: Chord = (45, [57, 60, 64, 67]);
const F: Chord = (41, [57, 60, 64, 65]);
const G: Chord = (43, [59, 62, 64, 67]);
const EM: Chord = (40, [59, 62, 64, 67]);
const DM: Chord = (38, [57, 60, 62, 65]);

const DAY_CHORDS: [Chord; 32] = [
    C, AM, F, G, EM, AM, DM, G, // A
    C, AM, F, G, EM, AM, DM, C, // A, coming home
    F, G, EM, AM, F, G, C, G, // B
    C, AM, F, G, EM, AM, DM, C, // A again
];

/// One bar of melody: (beat it starts on, length in beats, MIDI note).
type Bar = &'static [(f32, f32, u8)];

const A1: Bar = &[(0.0, 1.0, 76), (1.0, 1.0, 79), (2.0, 1.5, 84), (3.5, 0.5, 83)];
const A2: Bar = &[(0.0, 2.0, 81), (2.0, 1.0, 76), (3.0, 1.0, 79)];
const A3: Bar = &[(0.0, 1.5, 81), (1.5, 0.5, 79), (2.0, 1.0, 77), (3.0, 1.0, 81)];
const A4: Bar = &[(0.0, 3.0, 79), (3.0, 1.0, 74)];
const A5: Bar = &[(0.0, 1.0, 76), (1.0, 1.0, 79), (2.0, 1.5, 83), (3.5, 0.5, 81)];
const A6: Bar = &[(0.0, 2.0, 84), (2.0, 1.0, 81), (3.0, 1.0, 76)];
const A7: Bar = &[(0.0, 1.0, 77), (1.0, 1.0, 81), (2.0, 1.0, 74), (3.0, 1.0, 77)];
const A8: Bar = &[(0.0, 2.0, 79), (2.0, 1.0, 74), (3.0, 1.0, 71)];
const HOME7: Bar = &[(0.0, 1.0, 77), (1.0, 1.0, 76), (2.0, 1.0, 74), (3.0, 1.0, 71)];
const HOME8: Bar = &[(0.0, 4.0, 72)];

const DAY_MELODY: [Bar; 32] = [
    A1, A2, A3, A4, A5, A6, A7, A8,
    A1, A2, A3, A4, A5, A6, HOME7, HOME8,
    &[(0.0, 1.5, 84), (1.5, 0.5, 81), (2.0, 2.0, 77)],
    &[(0.0, 1.5, 83), (1.5, 0.5, 79), (2.0, 2.0, 74)],
    &[(0.0, 1.0, 79), (1.0, 1.0, 83), (2.0, 2.0, 76)],
    &[(0.0, 1.0, 81), (1.0, 1.0, 84), (2.0, 2.0, 88)],
    &[(0.0, 1.0, 84), (1.0, 1.0, 81), (2.0, 1.0, 84), (3.0, 1.0, 88)],
    &[(0.0, 1.5, 86), (1.5, 0.5, 83), (2.0, 2.0, 79)],
    &[(0.0, 1.0, 76), (1.0, 1.0, 79), (2.0, 2.0, 84)],
    &[(0.0, 1.0, 86), (1.0, 1.0, 83), (2.0, 1.0, 79), (3.0, 1.0, 74)],
    A1, A2, A3, A4, A5, A6, HOME7, HOME8,
];

const NIGHT_CHORDS: [Chord; 24] = [
    AM, F, C, G, AM, F, DM, EM, // A
    F, G, AM, AM, F, G, C, EM, // B
    AM, F, C, G, DM, EM, AM, AM, // A, coming home
];

const N1: Bar = &[(0.0, 1.5, 69), (1.5, 0.5, 72), (2.0, 2.0, 76)];
const N2: Bar = &[(0.0, 3.0, 77), (3.0, 1.0, 76)];
const N3: Bar = &[(0.0, 1.5, 79), (1.5, 0.5, 76), (2.0, 2.0, 72)];
const N4: Bar = &[(0.0, 3.0, 74), (3.0, 1.0, 71)];
const N7: Bar = &[(0.0, 1.5, 77), (1.5, 0.5, 76), (2.0, 2.0, 74)];

const NIGHT_MELODY: [Bar; 24] = [
    N1, N2, N3, N4, N1,
    &[(0.0, 2.0, 81), (2.0, 1.0, 79), (3.0, 1.0, 77)],
    N7,
    &[(0.0, 3.0, 71), (3.0, 1.0, 76)],
    &[(0.0, 1.0, 81), (1.0, 1.0, 84), (2.0, 2.0, 81)],
    &[(0.0, 1.0, 79), (1.0, 1.0, 83), (2.0, 2.0, 79)],
    &[(0.0, 2.0, 84), (2.0, 2.0, 76)],
    &[(0.0, 3.0, 81), (3.0, 1.0, 79)],
    &[(0.0, 1.0, 77), (1.0, 1.0, 81), (2.0, 2.0, 84)],
    &[(0.0, 1.5, 83), (1.5, 0.5, 81), (2.0, 2.0, 79)],
    &[(0.0, 2.0, 76), (2.0, 2.0, 79)],
    &[(0.0, 3.0, 76), (3.0, 1.0, 71)],
    N1, N2, N3, N4, N7,
    &[(0.0, 2.0, 76), (2.0, 1.0, 74), (3.0, 1.0, 71)],
    &[(0.0, 2.0, 72), (2.0, 1.0, 71), (3.0, 1.0, 72)],
    &[(0.0, 4.0, 69)],
];

// ----- Instruments -------------------------------------------------------------

/// A sine lookup table: much quicker than calling `sin` a hundred million times.
struct Sine(Vec<f32>);

impl Sine {
    const N: usize = 4096;

    fn new() -> Self {
        Sine((0..=Self::N).map(|i| (i as f32 / Self::N as f32 * TAU).sin()).collect())
    }

    /// `phase` in turns; any value.
    fn at(&self, phase: f32) -> f32 {
        let p = (phase - phase.floor()) * Self::N as f32;
        let i = (p as usize).min(Self::N - 1);
        self.0[i] + (self.0[i + 1] - self.0[i]) * (p - i as f32)
    }
}

fn hz(note: u8) -> f32 {
    440.0 * 2f32.powf((note as f32 - 69.0) / 12.0)
}

type Stereo = Vec<[f32; 2]>;

/// Adds a voice lasting `secs` from `start`. `voice(t)` is its sound `t`
/// seconds in; `pan` runs from -1 (left) to 1 (right).
fn add(out: &mut Stereo, start: f32, secs: f32, pan: f32, mut voice: impl FnMut(f32) -> f32) {
    let from = (start * SR as f32) as usize;
    let count = ((secs * SR as f32) as usize).min(out.len().saturating_sub(from));
    let (left, right) = ((1.0 - pan) * 0.5, (1.0 + pan) * 0.5);
    for i in 0..count {
        // Ease the last few milliseconds to zero so no voice ends in a click.
        let tail = ((count - i) as f32 / 400.0).min(1.0);
        let s = voice(i as f32 / SR as f32) * tail;
        out[from + i][0] += s * left;
        out[from + i][1] += s * right;
    }
}

/// Like a kalimba: a quick, woody pluck.
fn pluck(out: &mut Stereo, sine: &Sine, at: f32, note: u8, vol: f32, pan: f32) {
    let f = hz(note);
    add(out, at, 1.4, pan, |t| {
        let tone = sine.at(f * t) + 0.35 * sine.at(f * 2.0 * t) * (-t * 9.0).exp() + 0.2 * sine.at(f * 5.4 * t) * (-t * 40.0).exp();
        tone * (t * 300.0).min(1.0) * (-t * 3.6).exp() * vol
    });
}

/// A soft bell for the melody.
fn bell(out: &mut Stereo, sine: &Sine, at: f32, secs: f32, note: u8, vol: f32) {
    let f = hz(note);
    add(out, at, secs + 1.2, 0.08, |t| {
        let shimmer = 0.22 * (-t * 5.0).exp() * sine.at(f * 2.0 * t);
        let release = if t > secs { (-(t - secs) * 4.5).exp() } else { 1.0 };
        let vibrato = 0.0025 * (t * 1.5).min(1.0) * sine.at(5.0 * t);
        sine.at(f * t + shimmer + vibrato) * (t * 90.0).min(1.0) * (-t * 1.1).exp() * release * vol
    });
}

fn pad(out: &mut Stereo, sine: &Sine, at: f32, secs: f32, note: u8, vol: f32) {
    for (detune, pan) in [(0.9985, -0.7), (1.0015, 0.7)] {
        let f = hz(note) * detune;
        add(out, at, secs + 1.0, pan, |t| {
            let swell = (t / 0.7).min(1.0) * ((secs + 1.0 - t) / 1.0).clamp(0.0, 1.0);
            (sine.at(f * t) + 0.18 * sine.at(f * 2.0 * t) + 0.06 * sine.at(f * 3.0 * t)) * swell * vol
        });
    }
}

fn bass(out: &mut Stereo, sine: &Sine, at: f32, note: u8, vol: f32) {
    let f = hz(note);
    add(out, at, 1.6, 0.0, |t| {
        // The octave above lets it be heard on a phone's small speaker.
        (sine.at(f * t) + 0.45 * sine.at(f * 2.0 * t) + 0.12 * sine.at(f * 3.0 * t))
            * (t * 120.0).min(1.0)
            * (-t * 1.9).exp()
            * vol
    });
}

fn shaker(out: &mut Stereo, at: f32, vol: f32, pan: f32, seed: &mut u32) {
    let mut last = 0.0;
    add(out, at, 0.09, pan, |t| {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 17;
        *seed ^= *seed << 5;
        let white = *seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
        let bright = white - last; // keeps only the high, airy part
        last = white;
        bright * (t * 120.0).min(1.0) * (-t * 45.0).exp() * vol
    });
}

/// Echoes that bounce between the speakers, then a small, soft room.
fn space(wet: &Stereo, beat: f32, out: &mut Stereo) {
    let delay = (beat * 0.75 * SR as f32) as usize;
    let mut echo = vec![[0.0f32; 2]; wet.len()];
    for i in delay..wet.len() {
        let (s, e) = (wet[i - delay], echo[i - delay]);
        echo[i] = [0.5 * s[0] + 0.38 * e[1], 0.5 * s[1] + 0.38 * e[0]];
    }
    for ch in 0..2 {
        for (k, ms) in [29.7f32, 37.1, 41.1, 43.7].into_iter().enumerate() {
            let n = ((ms + ch as f32 * 0.7) * SR as f32 / 1000.0) as usize;
            let (mut line, mut damp) = (vec![0.0f32; n], 0.0f32);
            let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
            for i in 0..wet.len() {
                let past = line[i % n];
                damp += 0.45 * (past - damp);
                line[i % n] = wet[i][ch] + echo[i][ch] * 0.5 + damp * 0.78;
                out[i][ch] += past * 0.07 * sign;
            }
        }
        for i in 0..wet.len() {
            out[i][ch] += echo[i][ch] * 0.45;
        }
    }
}

// ----- Putting it together -----------------------------------------------------

fn render(piece: &Piece) -> Stereo {
    let sine = Sine::new();
    let bar_secs = 4.0 * piece.beat();
    let bars = piece.chords.len();
    let length = SILENCE + bars as f32 * bar_secs + RING_OUT + SILENCE;
    let mut dry = vec![[0.0; 2]; (length * SR as f32) as usize];
    let mut wet = dry.clone();
    let mut seed = 0x1234_5678;

    for bar in 0..bars {
        let start = SILENCE + bar as f32 * bar_secs;
        let beat = |b: f32| start + b * piece.beat();
        let (root, notes) = piece.chords[bar];
        let section = bar / 8;
        let last = bar + 1 == bars;

        for n in notes {
            pad(&mut dry, &sine, start, bar_secs, n, if section == 0 { 0.03 } else { 0.042 });
        }
        bass(&mut dry, &sine, start, root, 0.3);
        if !last {
            bass(&mut dry, &sine, beat(2.5), root + if bar % 2 == 0 { 7 } else { 12 }, 0.18);
        }

        let order = if section == 2 { piece.arpeggio_turned } else { piece.arpeggio };
        for (i, &k) in order.iter().enumerate().take(if last { 1 } else { 8 }) {
            let accent = if i % 4 == 0 { 0.15 } else { 0.11 };
            let pan = if i % 2 == 0 { -0.45 } else { 0.45 };
            pluck(&mut wet, &sine, beat(i as f32 * 0.5), notes[k] + 12, accent, pan);
        }

        for &(at, len, note) in piece.melody[bar] {
            bell(&mut wet, &sine, beat(at), len * piece.beat(), note, 0.28);
        }

        if piece.shaker && section > 0 && !last {
            for i in 0..8 {
                let vol = if i % 2 == 1 { 0.05 } else { 0.022 };
                shaker(&mut dry, beat(i as f32 * 0.5), vol, 0.3, &mut seed);
            }
        }
    }

    let mut out = dry;
    for (o, w) in out.iter_mut().zip(&wet) {
        o[0] += w[0];
        o[1] += w[1];
    }
    space(&wet, piece.beat(), &mut out);

    // Even out the level, and fade the very end into true silence.
    let peak = out.iter().flatten().fold(0.0f32, |m, s| m.max(s.abs())).max(1.0e-6);
    let silence = (SILENCE * SR as f32) as usize;
    let end = out.len() - silence;
    for (i, frame) in out.iter_mut().enumerate() {
        let fade = (end.saturating_sub(i) as f32 / (1.5 * SR as f32)).min(1.0);
        for s in frame {
            *s *= 0.9 / peak * fade;
        }
    }
    out
}

/// The whole piece as a 16-bit stereo WAV file.
pub fn wav(tune: Tune) -> Vec<u8> {
    let samples: Vec<f32> = render(tune.piece()).into_iter().flatten().collect();
    crate::audio::wav_file(&samples)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bar_of_the_tune_fits_and_stays_in_key() {
        for tune in Tune::ALL {
            let piece = tune.piece();
            assert_eq!(piece.chords.len(), piece.melody.len());
            for (bar, notes) in piece.melody.iter().enumerate() {
                let mut at = 0.0;
                for &(start, len, note) in *notes {
                    assert!(start >= at, "{tune:?} bar {bar}: notes overlap");
                    at = start + len;
                    // A minor has the same notes as C major.
                    assert!([0, 2, 4, 5, 7, 9, 11].contains(&(note % 12)), "{tune:?} bar {bar}: {note} is out of key");
                }
                assert!(at <= 4.0, "{tune:?} bar {bar} is too long");
            }
        }
    }

    #[test]
    fn loops_through_silence_and_never_clips() {
        for tune in Tune::ALL {
            let piece = tune.piece();
            let m = render(piece);
            let quiet = (SILENCE * SR as f32) as usize - 1;
            assert!(m[..quiet].iter().chain(&m[m.len() - quiet..]).flatten().all(|s| *s == 0.0));
            assert!(m.iter().flatten().all(|s| s.is_finite() && s.abs() <= 0.901));
            // Music all the way through: no silent bar.
            let bar_secs = 4.0 * piece.beat();
            for bar in 0..piece.chords.len() {
                let from = ((SILENCE + bar as f32 * bar_secs) * SR as f32) as usize;
                let part = &m[from..from + (bar_secs * SR as f32) as usize];
                let rms = (part.iter().flatten().map(|s| s * s).sum::<f32>() / (part.len() * 2) as f32).sqrt();
                assert!(rms > 0.03, "{tune:?} bar {bar} is too quiet: {rms}");
            }
        }
    }

    /// Writes the tunes to files to listen to:
    /// cargo test --release export_music -- --ignored
    #[test]
    #[ignore]
    fn export_music() {
        for tune in Tune::ALL {
            let name = format!("target/music-{tune:?}.wav").to_lowercase();
            std::fs::write(name, wav(tune)).unwrap();
        }
    }
}
