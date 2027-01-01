# Developing MoBe Bubble Shooter

Written in Rust with [macroquad](https://macroquad.rs).

- `cargo run --release` starts the game, and `cargo test --release` runs the tests.
- In a debug build, `1`, `2` and `3` load a bomb, a rainbow and paint, and `0` wins the level.
- To see the phone layout on a computer, run a debug build with `MOBE_PHONE` set. In PowerShell: `$env:MOBE_PHONE=1; cargo run`.
- On Linux, install the ALSA development package first (`libasound2-dev` on Ubuntu).

## Android

You need Python 3, Rust, a JDK (11 or newer) and the Android SDK with a platform (35 or newer), the build tools and the NDK.

```
rustup target add aarch64-linux-android
python android/build.py
```

The app lands in `android/build`. `--install` puts it on a phone connected with USB debugging on. `--throwaway-key` builds without the real key; that app can't update a released one.

## Signing

Android only installs an update signed with the same key as the installed app. Releases are signed with the key in the repository secret `ANDROID_KEYSTORE_BASE64`. Never commit the key, and keep a backup.

## Making levels

All levels live in `assets/levels.txt`, a plain text file that's built into the game. The comment at the top of that file explains the format. Each level has a short header (name, goal, misses, shots, timer, par, and an optional tip shown until the first shot) followed by its board. Board letters:
- `R G B Y P O`: colours; lowercase is the same colour frozen in ice.
- `1 2 3 4 5 6`: chameleons that start as those colours.
- `*`: star. `@`: bomb. `=`: lightning. `#`: stone. `.`: empty.

`cargo test` checks every level: row lengths, every bubble attached to the top, the goal matching the board, and some way to lose.

## Balancing with the test player

`src/bot.rs` is an automated player that uses the real game rules. It tries every landing spot with both bubbles on a copy of the game and picks a good move. It has two skill settings, strong and casual; casual aims less precisely and makes more mistakes.

```
cargo test --release balance_report -- --ignored --nocapture
```

This plays every level 24 times at each skill. For each level it reports the win rate, typical and 80th-percentile shots, and suggested par and shot limits. `BOT_RUNS=50` changes the number of runs; `BOT_WORLD=3` checks one world only. `daily_report` does the same for the daily challenge's weekday themes. `score_curve` shows how points build up on score levels, which helps when choosing targets. The pars and limits in `levels.txt` came from these reports.

## Scoring

- 10 per popped bubble, plus a big-group bonus of 10 × (size − 3)²
- 20 per dropped bubble, plus a chain bonus of 5 × (number dropped)²
- **Combo multiplier**: each shot in a row that clears something adds ×0.5, up to ×3. A miss resets it.

## Endless

More colours arrive at 2,000 and 6,000 points, fewer misses per new row are allowed at 3,000, 8,000 and 15,000, and new rows start to hold bombs after 4,000, stones after 5,000, paint pots after 7,000, ice after 10,000, chameleons after 12,000 and clocks after 20,000. Clearing the board gives +1,000 and a fresh set of rows.

## Music and graphics

The two tunes are original to this game and generated when it starts, so there's no audio file. A calmer one plays in Relaxed and from world 4 on. The notes are at the top of `src/music.rs`, and the volume is `MUSIC_VOLUME` in `src/config.rs`. To hear them on their own, run `cargo test --release export_music -- --ignored`, which writes `target/music-day.wav` and `target/music-night.wav`.

- **Smooth edges:** the scene is drawn off-screen at up to 2x resolution and scaled down.
- **Bubbles:** shaded and glossy, from sprites the game generates when it starts.
- **Post-processing:** a bloom pass, a shockwave and board wobble, a vignette and a pulsing red danger glow.
- **Older devices:** everything but text and the backdrop is drawn from one sprite sheet, and shapes come from `src/shapes.rs` instead of macroquad for the same reason: each change of texture costs time. Letters are prepared in a few sizes when the game starts, because a new one means sending all of them to the graphics chip again. Files are written on their own thread.
- **Fallback:** if a machine can't compile the shaders, the game falls back to plain drawing and still runs.

Tuning starts in `gfx.rs`: bloom threshold (`BRIGHT`), `bloom_amount`, vignette strength (`COMPOSITE`).

## Trying out updates

The version comes from `Cargo.toml`, for Android too. In a debug build, `MOBE_UPDATE=ready` shows the menus as they are with an update waiting; `checking`, `current`, `failed`, `downloading`, `installing` and `byhand` work as well.

To try a real update, set `MOBE_UPDATE_URL` while building. The game then asks that address instead of GitHub; it should answer like GitHub's [latest release](https://api.github.com/repos/MoBeReal/mobe-bubble-shooter/releases/latest) does, with `tag_name` and `assets`.

## Files

| File | What's in it |
|---|---|
| `src/config.rs` | Layout, colours and **all tuning knobs** (shot speed, stickiness, springs, specials) |
| `src/grid.rs` | Hex grid maths, matching, floating detection, collision |
| `src/game.rs` | Rules: shooting, landing, specials, scoring, rows, difficulty (plus tests) |
| `src/effects.rs` | Visual-only: particles, wobble springs, score popups, shake |
| `src/render.rs` | Drawing the background, board, cannon, particles, HUD, menus and overlays |
| `src/gfx.rs` | Generated bubble sprites, the font, shaders (bloom, shockwave, wobble, vignette, danger glow, rainbow) and the render-to-texture pipeline |
| `src/platform.rs` | Window focus and keeping the cursor in the window (Windows); system bars, visibility and leaving the app (Android); downloading and installing updates (both) |
| `src/touch.rs` | Tracks the aiming finger and steadies the aim as it lifts |
| `android/` | The Android app around the game: Java shell, manifest, icon and build script |
| `src/audio.rs` | Sound effects, synthesized in code at start-up (no asset files) |
| `src/music.rs` | The background music, composed and synthesized in code |
| `src/levels.rs` | Loads and checks `assets/levels.txt` (worlds, goals, limits, par) |
| `src/daily.rs` | Builds each day's challenge from the date |
| `src/dice.rs` | The random numbers behind the rules |
| `src/awards.rs` | Awards and what earns them |
| `src/bot.rs` | Automated test player and balance reports (test builds only) |
| `src/save.rs` | Best scores, unlocked levels and the settings |
| `src/resume.rs` | Unfinished games, kept so they can be continued |
| `src/update.rs` | The version number, and finding and checking updates |
| `src/ui.rs` | Crisp text at any window size, buttons, input |

## Releases

1. Set the version in `Cargo.toml`, run `cargo build` so that `Cargo.lock` follows, and commit.
2. Push, then push a matching tag, such as `v0.10.1`.

GitHub builds the `.exe` and the `.apk` and publishes them. It stops if the tag doesn't match the version. Keep the endings of the file names, because the updater looks for them.
