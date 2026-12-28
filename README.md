# MoBe Bubble Shooter

A bubble shooter for Windows and Android, with 90 levels in nine worlds, a daily challenge, and endless, relaxed and against-the-clock modes.

![A level in MoBe Bubble Shooter](docs/screenshot.png)

## Download

**Windows:** get the latest `MoBeBubbleShooter-…-windows-x64.exe` from [Releases](https://github.com/MoBeReal/mobe-bubble-shooter/releases). There's nothing to install: put it anywhere and double-click it. Windows may warn about an unknown publisher the first time, because the program isn't digitally signed: choose **More info**, then **Run anyway**.

**Android:** open the `MoBeBubbleShooter-…-android.apk` from the same page. Android asks once to allow installing apps from your browser. You need Android 8 or later and a 64-bit phone.

## How to play

Match three or more bubbles of the same colour to pop them. Anything left hanging falls off for bonus points. Each shot that pops nothing uses up a dot in the top right; when they run out, a new row drops in. Don't let the bubbles cross the red line.

Shots in a row that clear something raise the score multiplier, up to ×3. Clearing eight or more bubbles at once earns a special bubble: a bomb, a rainbow or paint. **Help** on the menu shows every special bubble and what it does.

- **Levels:** clear the board, free the stars or reach a score, and earn up to three stars.
- **Daily challenge:** one board a day, the same for everyone. You can catch up on the last seven.
- **Endless:** rows keep coming, faster and with more surprises.
- **Rush:** as many points as you can in two minutes.
- **Relaxed:** no new rows, no losing, and **Undo**.

Close the game whenever you like: it keeps your place.

## Controls

| Action | Computer | Phone |
|---|---|---|
| Aim | Mouse, or Left and Right (A, D); Shift or the mouse wheel for fine aim | Slide above the cannon |
| Shoot | Click, Up, W or Enter | Lift your finger |
| Cancel a shot | | Slide down to the cannon, then lift |
| Swap the two bubbles | Right-click or Space | Tap either one |
| Pause | Esc | Pause button or Back |
| Sound effects, music | M, N | **Settings** |

**Settings** also has **Colour symbols**, which mark each colour with a shape, **Calm effects**, without shaking and flashing, and **Simple graphics** for slower devices.

## Updates

The game downloads new versions from GitHub by itself and checks them. On Windows, the new version runs the next time you start the game, or right away with **Restart**. On Android, tap **Install** on the main menu. **Automatic updates** in the settings turns this off.

## Your data

On Windows, progress is in `%APPDATA%\bubble_shooter`. On Android it's in the app's own storage, which uninstalling erases. Nothing about you or your games is sent anywhere.

## Build

Install [Rust](https://rustup.rs), then:

```
cargo run --release
```

See [DEVELOPING.md](docs/DEVELOPING.md) for Android, making levels, the code and releases.

## License

[MIT](LICENSE). The Fredoka font has its own license, in `assets/Fredoka-OFL.txt`.
