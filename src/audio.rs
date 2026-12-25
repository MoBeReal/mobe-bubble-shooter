//! Sound effects, synthesized at start-up into in-memory WAV files, so the game
//! needs no asset files. To use your own sounds instead, replace an entry in
//! `synth_all` with `include_bytes!("../assets/pop.wav").to_vec()`.

use crate::config::{MUSIC_PAUSED, MUSIC_VOLUME};
use crate::music::{self, Tune};
use macroquad::audio::{load_sound_from_bytes, play_sound, set_sound_volume, stop_sound, PlaySoundParams, Sound};
use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::thread::JoinHandle;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sfx {
    Shoot,
    Land,
    /// Cascade step; the pitch rises with the index.
    Pop(u8),
    Drop,
    Row,
    Warning,
    Special,
    Bomb,
    Paint,
    Win,
    Lose,
    Click,
    /// Ice thawing.
    Crack,
    /// A star freed.
    Star,
    /// Lightning along a row.
    Zap,
}

const POP_VARIANTS: usize = 8;

impl Sfx {
    fn index(self) -> usize {
        match self {
            Sfx::Shoot => 0,
            Sfx::Land => 1,
            Sfx::Drop => 2,
            Sfx::Row => 3,
            Sfx::Warning => 4,
            Sfx::Special => 5,
            Sfx::Bomb => 6,
            Sfx::Paint => 7,
            Sfx::Win => 8,
            Sfx::Lose => 9,
            Sfx::Click => 10,
            Sfx::Crack => 11,
            Sfx::Star => 12,
            Sfx::Zap => 13,
            Sfx::Pop(i) => 14 + (i as usize).min(POP_VARIANTS - 1),
        }
    }
}

pub struct Audio {
    sounds: Vec<Option<Sound>>,
    pub muted: bool,
    pub music_on: bool,
    /// 0 to 1, on top of how loud each is by nature.
    pub sound_volume: f32,
    pub music_volume: f32,
    music: Music,
}

/// The background music, which arrives a moment after the game opens.
enum Music {
    None,
    /// Being composed on their own threads, so the menu appears straight away.
    Coming(Vec<JoinHandle<Vec<u8>>>),
    /// Handing them to the sound library, which holds up the game for a moment
    /// each time, so they go one by one with a pause (`wait`, in seconds) after.
    Loading { wavs: VecDeque<Vec<u8>>, done: Vec<Track>, wait: f32 },
    /// In the order of `Tune::ALL`.
    Ready(Vec<Track>),
}

struct Track {
    sound: Sound,
    playing: bool,
    volume: f32,
}

impl Audio {
    pub async fn load(muted: bool, music_on: bool) -> Self {
        let mut sounds = Vec::new();
        for wav in synth_all() {
            sounds.push(load_sound_from_bytes(&wav).await.ok());
        }
        let coming = Tune::ALL.map(|tune| std::thread::spawn(move || music::wav(tune)));
        Audio { sounds, muted, music_on, sound_volume: 1.0, music_volume: 1.0, music: Music::Coming(coming.into()) }
    }

    /// Call every frame: starts, fades and stops the music, and changes over
    /// to `tune`. `paused` turns it down while the pause screen is up.
    pub async fn update(&mut self, dt: f32, paused: bool, tune: Tune) {
        if let Music::Coming(threads) = &mut self.music {
            // Loading a tune can make the one that's playing stutter, so wait for both.
            if !threads.iter().all(|t| t.is_finished()) {
                return;
            }
            let wavs = std::mem::take(threads).into_iter().filter_map(|t| t.join().ok()).collect();
            self.music = Music::Loading { wavs, done: Vec::new(), wait: 0.0 };
        }
        if let Music::Loading { wavs, done, wait } = &mut self.music {
            *wait -= dt;
            if *wait > 0.0 {
                return;
            }
            if let Some(wav) = wavs.pop_front() {
                if let Ok(sound) = load_sound_from_bytes(&wav).await {
                    done.push(Track { sound, playing: false, volume: 0.0 });
                }
                *wait = 0.3;
                return;
            }
            let tracks = std::mem::take(done);
            self.music = if tracks.len() == Tune::ALL.len() { Music::Ready(tracks) } else { Music::None };
        }
        let Music::Ready(tracks) = &mut self.music else { return };
        for (track, its_tune) in tracks.iter_mut().zip(Tune::ALL) {
            let wanted = self.music_on && its_tune == tune;
            let target = match (wanted, paused) {
                (false, _) => 0.0,
                (true, true) => MUSIC_VOLUME * self.music_volume * MUSIC_PAUSED,
                (true, false) => MUSIC_VOLUME * self.music_volume,
            };
            if wanted && !track.playing {
                track.playing = true;
                play_sound(&track.sound, PlaySoundParams { looped: true, volume: track.volume });
            }
            if track.playing && track.volume != target {
                // Fade over about half a second.
                let step = MUSIC_VOLUME * 2.0 * dt;
                track.volume += (target - track.volume).clamp(-step, step);
                set_sound_volume(&track.sound, track.volume);
            }
            if !wanted && track.playing && track.volume == 0.0 {
                track.playing = false;
                stop_sound(&track.sound);
            }
        }
    }

    /// No sounds at all (used by tests).
    #[allow(dead_code)]
    pub fn silent() -> Self {
        Audio { sounds: Vec::new(), muted: true, music_on: false, sound_volume: 0.0, music_volume: 0.0, music: Music::None }
    }

    pub fn play(&self, s: Sfx) {
        if self.muted {
            return;
        }
        if let Some(Some(sound)) = self.sounds.get(s.index()) {
            play_sound(sound, PlaySoundParams { looped: false, volume: 0.8 * self.sound_volume });
        }
    }
}

// ---------------------------------------------------------------------------
// Tiny synthesizer
// ---------------------------------------------------------------------------

const SR: f32 = 44100.0;

#[derive(Clone, Copy)]
enum Wave {
    Sine,
    Tri,
    Square,
    /// White noise through a one-pole low-pass; smaller = darker.
    Noise(f32),
}

struct Buf(Vec<f32>);

impl Buf {
    fn new(secs: f32) -> Self {
        Buf(vec![0.0; (secs * SR) as usize])
    }

    /// Adds a voice whose pitch sweeps exponentially from f0 to f1 and whose
    /// volume decays as (1 - t)^decay.
    #[allow(clippy::too_many_arguments)]
    fn add(&mut self, start: f32, dur: f32, f0: f32, f1: f32, wave: Wave, vol: f32, decay: f32) {
        let s0 = (start * SR) as usize;
        let n = (dur * SR) as usize;
        let mut phase = 0.0f32;
        let mut lp = 0.0f32;
        let mut seed: u32 = 0x9E37_79B9 ^ (s0 as u32).wrapping_mul(31) ^ (f0 as u32);
        for i in 0..n {
            let idx = s0 + i;
            if idx >= self.0.len() {
                break;
            }
            let p = i as f32 / n as f32;
            let f = f0 * (f1 / f0).powf(p);
            phase = (phase + f / SR).fract();
            let x = match wave {
                Wave::Sine => (phase * TAU).sin(),
                Wave::Tri => 1.0 - 4.0 * (phase - 0.5).abs(),
                Wave::Square => ((phase * TAU).sin() * 3.0).tanh(),
                Wave::Noise(a) => {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    let white = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
                    lp += a * (white - lp);
                    lp * (1.0 / a.sqrt()).min(4.0)
                }
            };
            let attack = (i as f32 / (0.004 * SR)).min(1.0);
            let env = attack * (1.0 - p).powf(decay);
            self.0[idx] += x * env * vol;
        }
    }

    fn wav(&self) -> Vec<u8> {
        let stereo: Vec<f32> = self.0.iter().flat_map(|&s| [s.tanh(); 2]).collect();
        wav_file(&stereo)
    }
}

/// 16-bit stereo PCM WAV from samples in -1..1, left and right alternating.
pub fn wav_file(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&2u16.to_le_bytes()); // stereo
    out.extend_from_slice(&(SR as u32).to_le_bytes());
    out.extend_from_slice(&(SR as u32 * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        out.extend_from_slice(&((s * 32000.0) as i16).to_le_bytes());
    }
    out
}

fn notes(buf: &mut Buf, freqs: &[f32], gap: f32, dur: f32, last: f32, wave: Wave, vol: f32) {
    for (i, &f) in freqs.iter().enumerate() {
        let d = if i + 1 == freqs.len() { last } else { dur };
        buf.add(i as f32 * gap, d, f, f, wave, vol, 1.5);
        buf.add(i as f32 * gap, d, f * 2.0, f * 2.0, Wave::Tri, vol * 0.25, 2.0);
    }
}

/// All sounds, in `Sfx::index` order.
fn synth_all() -> Vec<Vec<u8>> {
    let mut out = Vec::new();

    let mut b = Buf::new(0.15); // Shoot
    b.add(0.0, 0.12, 1.0, 1.0, Wave::Noise(0.3), 0.22, 2.0);
    b.add(0.0, 0.09, 380.0, 760.0, Wave::Sine, 0.16, 1.5);
    out.push(b.wav());

    let mut b = Buf::new(0.15); // Land
    b.add(0.0, 0.13, 200.0, 95.0, Wave::Sine, 0.55, 2.5);
    b.add(0.0, 0.025, 1.0, 1.0, Wave::Noise(0.6), 0.25, 1.0);
    out.push(b.wav());

    let mut b = Buf::new(0.4); // Drop
    b.add(0.0, 0.38, 950.0, 260.0, Wave::Sine, 0.22, 1.2);
    b.add(0.0, 0.3, 1.0, 1.0, Wave::Noise(0.05), 0.12, 1.5);
    out.push(b.wav());

    let mut b = Buf::new(0.5); // Row
    b.add(0.0, 0.45, 1.0, 1.0, Wave::Noise(0.04), 0.55, 2.0);
    b.add(0.0, 0.35, 85.0, 42.0, Wave::Sine, 0.65, 2.0);
    out.push(b.wav());

    let mut b = Buf::new(0.25); // Warning
    b.add(0.0, 0.07, 880.0, 880.0, Wave::Square, 0.16, 0.5);
    b.add(0.12, 0.07, 880.0, 880.0, Wave::Square, 0.16, 0.5);
    out.push(b.wav());

    let mut b = Buf::new(0.6); // Special
    notes(&mut b, &[1047.0, 1319.0, 1568.0, 2093.0], 0.08, 0.22, 0.3, Wave::Sine, 0.22);
    out.push(b.wav());

    let mut b = Buf::new(0.8); // Bomb
    b.add(0.0, 0.75, 1.0, 1.0, Wave::Noise(0.06), 0.9, 2.5);
    b.add(0.0, 0.5, 95.0, 35.0, Wave::Sine, 0.9, 2.0);
    b.add(0.0, 0.08, 1.0, 1.0, Wave::Noise(0.7), 0.4, 1.0);
    out.push(b.wav());

    let mut b = Buf::new(0.35); // Paint
    b.add(0.0, 0.3, 500.0, 950.0, Wave::Sine, 0.2, 1.0);
    b.add(0.03, 0.3, 750.0, 1400.0, Wave::Sine, 0.12, 1.0);
    out.push(b.wav());

    let mut b = Buf::new(1.0); // Win
    notes(&mut b, &[523.0, 659.0, 784.0, 1047.0], 0.13, 0.3, 0.6, Wave::Sine, 0.25);
    out.push(b.wav());

    let mut b = Buf::new(1.0); // Lose
    notes(&mut b, &[392.0, 330.0, 262.0], 0.22, 0.35, 0.55, Wave::Square, 0.14);
    out.push(b.wav());

    let mut b = Buf::new(0.05); // Click
    b.add(0.0, 0.035, 1300.0, 900.0, Wave::Sine, 0.2, 2.0);
    out.push(b.wav());

    let mut b = Buf::new(0.25); // Crack
    b.add(0.0, 0.05, 1.0, 1.0, Wave::Noise(0.9), 0.35, 1.5);
    b.add(0.03, 0.12, 2400.0, 1800.0, Wave::Tri, 0.12, 2.0);
    b.add(0.07, 0.15, 1.0, 1.0, Wave::Noise(0.7), 0.15, 2.0);
    out.push(b.wav());

    let mut b = Buf::new(0.9); // Star
    notes(&mut b, &[1568.0, 2093.0, 2637.0, 3136.0], 0.06, 0.25, 0.5, Wave::Sine, 0.2);
    out.push(b.wav());

    let mut b = Buf::new(0.45); // Zap
    b.add(0.0, 0.3, 1.0, 1.0, Wave::Noise(0.8), 0.35, 2.5);
    b.add(0.0, 0.22, 2600.0, 180.0, Wave::Square, 0.16, 1.5);
    b.add(0.06, 0.35, 120.0, 50.0, Wave::Sine, 0.4, 2.0);
    out.push(b.wav());

    for i in 0..POP_VARIANTS {
        // Pops climb two semitones per step of a cascade.
        let f = 560.0 * 2f32.powf(i as f32 * 2.0 / 12.0);
        let mut b = Buf::new(0.12);
        b.add(0.0, 0.09, f * 1.5, f, Wave::Sine, 0.38, 2.0);
        b.add(0.0, 0.05, f * 3.0, f * 2.0, Wave::Tri, 0.08, 2.0);
        b.add(0.0, 0.012, 1.0, 1.0, Wave::Noise(0.8), 0.15, 1.0);
        out.push(b.wav());
    }
    out
}
