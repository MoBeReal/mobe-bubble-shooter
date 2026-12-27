# MoBe Bubble Shooter

A bubble shooter for Windows and Android with 90 levels in nine worlds, a daily challenge, and endless, relaxed and against-the-clock modes, written in Rust with [macroquad](https://macroquad.rs).

![A level in MoBe Bubble Shooter](docs/screenshot.png)

## Download

Get the latest `MoBeBubbleShooter-…-windows-x64.exe` from [Releases](https://github.com/MoBeReal/mobe-bubble-shooter/releases). There's nothing to install: put it anywhere and double-click it. Windows may warn about an unknown publisher the first time, because the program isn't digitally signed: choose **More info**, then **Run anyway**.

To build it yourself, install [Rust](https://rustup.rs) and run this in the project folder:

```
cargo run --release
```

The game [updates itself](#updates) from then on.

### Android

Open the `MoBeBubbleShooter-…-android.apk` file on the phone and allow installing from that app when Android asks. It needs Android 8 or newer and a 64-bit ARM phone. See [Building for Android](#building-for-android) to make the file yourself.

## How to play

Match three or more of the same colour to pop them. Anything left hanging falls off for bonus points. Each shot that pops nothing uses up one of the dots in the top-right; when they run out, a new row drops in. Don't let the bubbles cross the red line.

| Control | Action |
|---|---|
| Mouse | Aim (the dotted line and outline show where the bubble will land, and rings mark what it would pop; arrows mark what would fall, and dots what a paint pot would colour) |
| Mouse wheel | Nudge the aim half a degree per notch, for precise shots |
| Left / Right arrows (or A / D) | Turn the aim; hold Shift for fine control |
| Left click, Up, W or Enter | Shoot |
| Right click / Space | Swap current and next bubble |
| Up / Down or Tab, then Enter | Choose buttons on the menus. Enter alone resumes, or goes to the next level |
| Esc | Pause (frees the mouse); from the pause screen you can restart or quit to the menu |
| M | Sound effects on/off |
| N | Music on/off |
| 1 / 2 / 3 / 0 | *Debug builds only:* load a bomb / rainbow / paint bubble; 0 wins the current level |

While you're playing, the mouse cursor is kept inside the game window so the aim never lets go at the edge. It's released on menus, on the end screen and while paused. Switching to another window (Alt-Tab) pauses the game automatically, so the click that brings you back can't fire a shot by accident.

### On a phone

| Touch | Action |
|---|---|
| Slide anywhere above the cannon | Aim |
| Lift your finger | Shoot |
| Slide down to the cannon, then lift | Cancel the shot |
| Tap the next or loaded bubble | Swap them |
| Swipe sideways on the level list | Next or previous world |
| Pause button, or Back | Pause; Back again resumes |
| Back on the main menu | Leave the game |

Leaving the app for any reason pauses the game. If Android closes the app while it's in the background, your game is still there next time.

**Settings**, on the menu and the pause screen, has the music and sound volumes, **Colour symbols**, which marks each colour with its own shape for anyone who finds some colours hard to tell apart, and **Calm effects**, which turns off shaking and flashing. If the game runs slowly on an older phone or tablet, turn on **Simple graphics**: it leaves out the glow, shadows and moving lights. **Automatic updates** can be switched off there too. The version number is at the bottom, and on the main menu.

### Updates

When the game starts, and every six hours while it's open, it looks on this project's GitHub page for a newer release and downloads it in the background. A file is only used if it matches the SHA-256 checksum GitHub lists for it. Nothing about you or your games is sent.

- **Windows**: the new version takes the place of the `.exe` you started, so it runs the next time you open the game, or straight away with **Restart** on the main menu. The file keeps its name, even if that has an older version number in it.
- **Android**: tap **Install** on the main menu. Android asks you to confirm, and closes the game while it updates. The first time, it also asks you to allow the game to install apps.

If the game can't replace its own file, for example in a protected folder, the button opens the download page instead. With **Automatic updates** off, it only looks when you press **Check now** in the settings.

## Modes

- **Endless**: rows keep coming. More colours arrive at 2,000 and 6,000 points, you're allowed fewer misses per new row at 3,000, 8,000 and 15,000, and new rows start to hold bombs after 4,000, stones after 5,000, paint pots after 7,000, ice after 10,000, chameleons after 12,000 and clocks after 20,000. The top of the screen shows what comes next. Clearing the board gives +1,000 and a fresh set of rows.
- **Rush**: two minutes, starting with your first shot, to score as much as you can. Clearing eight or more bubbles with one shot wins three more seconds. Pausing stops the clock.
- **Relaxed**: like Endless without the pressure. No new rows arrive and you can't lose; if the board gets too low, the lower part falls away. **Undo** (or Z) takes back your last shot.
- **Levels**: 90 hand-made levels in nine worlds (Basics, Stars, Ice and Fire, Pressure, Chameleons, Storm, Clockwork, Paint Shop, Gallery). Each world introduces a new idea and ends with a harder board; the last one is a mix, and some of its boards are pictures. Finishing a level unlocks the next and earns 1 to 3 stars, depending on how many shots you took compared with the level's par. The stars next to the cannon show what you'd earn now and how many shots you have before losing one. After losing a level three times in a row, you can skip it.
- **Daily challenge**: one new board every day, the same for everyone, with a theme for each weekday. Beat it in as few shots as you can, and come back each day to build a streak. **Copy result** puts a line about your win on the clipboard, to send to a friend. Once today's is done, the button opens the last seven, so you can catch up on ones you missed, which mends your streak. A new day starts at midnight UTC.

**Help** on the menu shows every special bubble and what it does. **Records** shows your best results, lifetime totals and awards.

An unfinished game is kept if you close the game: choose the same mode or level to carry on. Quitting Endless, Relaxed or the daily challenge to the menu keeps it too, while quitting a level or Rush gives it up.

## Scoring

- 10 per popped bubble, plus a big-group bonus of 10 × (size − 3)²
- 20 per dropped bubble, plus a chain bonus of 5 × (number dropped)²
- **Combo multiplier**: each shot in a row that clears something adds ×0.5, up to ×3. A miss resets it.

## Level goals

- **Clear the board**: pop or drop every coloured bubble.
- **Free the stars**: drop every star bubble by cutting it loose (or blast it with a bomb).
- **Reach a score**: hit the target, or clear the board.

Some levels add pressure:
- **Shot limit**: lose if you run out of shots.
- **Ceiling timer**: a new row drops every few seconds instead of after misses. The clock starts with your first shot.

## Board bubbles

- **Star**: can't be matched; it's freed when it drops. Worth 100 points.
- **Ice**: a coloured bubble that won't match until a pop right next to it thaws it.
- **Board bomb**: goes off when anything next to it is destroyed, clearing its neighbours. Bombs set each other off in chains.
- **Chameleon**: a coloured bubble that changes colour after every shot. The dots on it show which colour comes next.
- **Lightning**: clears its whole row, stones included, when anything next to it is destroyed.
- **Clock**: a coloured bubble with a number that counts down with every shot. At zero it turns to stone.
- **Paint pot**: a coloured bubble with a drop on it. When it pops, the coloured bubbles right next to it take its colour.
- **Stone**: can't be matched; it falls when cut loose or when a bomb hits it.

## Special bubbles

Clearing 8 or more bubbles with one shot earns a special as your next bubble. There's also a small random chance of being dealt one.

- **Bomb**: clears everything within about two rings, including stones.
- **Rainbow**: becomes whichever neighbouring colour makes the biggest group.
- **Paint**: repaints the group it hits in its own colour, then sticks. Good for joining groups.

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

### Building for Android

You need Python 3, [Rust](https://rustup.rs), a JDK (11 or newer) and the Android SDK. In Android Studio's SDK Manager, install a platform (API 35 or newer), the build tools and the NDK. Then:

```
rustup target add aarch64-linux-android
python android/build.py
```

The app lands in `android/build`. Add `--install` to put it straight on a phone connected with USB debugging on.

The app is signed with `release.keystore`, from `android-keys/mobe-bubble-shooter` next to the project folder, or else from `android/signing`, which git ignores. Android only accepts an update signed with the same key, so the build stops if there is no key. Back the key up and never publish it. To only try the build, add `--throwaway-key`: that app can't update a released one.

To try the phone layout on a computer, run a debug build with `MOBE_PHONE=1` set; the mouse stands in for a finger. In PowerShell: `$env:MOBE_PHONE=1; cargo run`.

#### Android builds on GitHub

`.github/workflows/build.yml` builds the Android app next to the Windows one. To sign it with your own key, add a repository secret named `ANDROID_KEYSTORE_BASE64` holding `release.keystore` encoded as Base64. Without the secret, the workflow only checks that the app builds and doesn't publish it.

### Music

The two tunes are original to this game and generated when it starts, so there's no audio file. A calmer one plays in Relaxed and from world 4 on. The notes are at the top of `src/music.rs`, and the volume is `MUSIC_VOLUME` in `src/config.rs`. To hear them on their own, run `cargo test --release export_music -- --ignored`, which writes `target/music-day.wav` and `target/music-night.wav`.

### Making levels

All levels live in `assets/levels.txt`, a plain text file that's built into the game. The comment at the top of that file explains the format. Each level has a short header (name, goal, misses, shots, timer, par, and an optional tip shown until the first shot) followed by its board. Board letters:
- `R G B Y P O`: colours; lowercase is the same colour frozen in ice.
- `1 2 3 4 5 6`: chameleons that start as those colours.
- `*`: star. `@`: bomb. `=`: lightning. `#`: stone. `.`: empty.

`cargo test` checks every level: row lengths, every bubble attached to the top, the goal matching the board, and some way to lose.

### Balancing with the test player

`src/bot.rs` is an automated player that uses the real game rules. It tries every landing spot with both bubbles on a copy of the game and picks a good move. It has two skill settings, strong and casual; casual aims less precisely and makes more mistakes.

```
cargo test --release balance_report -- --ignored --nocapture
```

This plays every level 24 times at each skill. For each level it reports the win rate, typical and 80th-percentile shots, and suggested par and shot limits. `BOT_RUNS=50` changes the number of runs; `BOT_WORLD=3` checks one world only. `daily_report` does the same for the daily challenge's weekday themes. `score_curve` shows how points build up on score levels, which helps when choosing targets. The pars and limits in `levels.txt` came from these reports.

### Graphics

- **Smooth edges:** the scene is drawn off-screen at up to 2x resolution and scaled down.
- **Bubbles:** shaded and glossy, from sprites the game generates when it starts.
- **Font:** the bundled Fredoka font (`assets/`, SIL Open Font License, licence text included).
- **Post-processing:** a bloom pass, a shockwave and board wobble, a vignette and a pulsing red danger glow.
- **Fallback:** if a machine can't compile the shaders, the game falls back to plain drawing and still runs.

Tuning starts in `gfx.rs`: bloom threshold (`BRIGHT`), `bloom_amount`, vignette strength (`COMPOSITE`).

### Trying out updates

The version comes from `Cargo.toml`, for Android too. In a debug build, `MOBE_UPDATE=ready` shows the menus as they are with an update waiting; `checking`, `current`, `failed`, `downloading`, `installing` and `byhand` work as well.

To try a real update, set `MOBE_UPDATE_URL` while building. The game then asks that address instead of GitHub; it should answer like GitHub's [latest release](https://api.github.com/repos/MoBeReal/mobe-bubble-shooter/releases/latest) does, with `tag_name` and `assets`.

### Icon and console window

- **Console window:** the game runs as a normal Windows app, so no console window opens with it (`windows_subsystem` in `main.rs`).
- **.exe icon:** `build.rs` embeds `assets/icon/bubble_shooter.ico` into the `.exe`, so it shows in File Explorer and on shortcuts. This uses the Windows resource compiler, which comes with the Visual Studio Build Tools that Rust already relies on. If the compiler is missing, the build still succeeds and prints a warning.
- **Window icon:** the title bar, taskbar and Alt-Tab icon comes from the `icon_*.rgba` files.

### Save file

- Windows: `%APPDATA%\bubble_shooter\save.txt`
- Android: the app's private storage, removed if you uninstall the app
- macOS/Linux: `~/.local/share/bubble_shooter/save.txt`

Delete it to reset progress. Unfinished games are in `endless.txt`, `relaxed.txt`, `level.txt` and `daily.txt` next to it.

### Linux note

Sound needs the ALSA development package to build (`sudo apt install libasound2-dev`). Windows and macOS need nothing extra.

## License

[MIT](LICENSE). The bundled Fredoka font has its own licence, in `assets/Fredoka-OFL.txt`.
