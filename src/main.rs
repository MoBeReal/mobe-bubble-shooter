// Run as a normal Windows app, without a console window behind the game.
#![windows_subsystem = "windows"]

//! MoBe Bubble Shooter.
//!
//! Controls: mouse to aim, left click to shoot, right click or Space to swap,
//! M to toggle sound, N to toggle music, Esc to go back to the menu. On Android: slide to aim,
//! lift to shoot, tap the bubbles to swap, Back to pause.

#[cfg(test)]
mod bot;
mod audio;
mod awards;
mod config;
mod daily;
mod dice;
mod effects;
mod game;
mod gfx;
mod grid;
mod levels;
mod music;
mod platform;
mod render;
mod resume;
mod save;
mod shapes;
mod touch;
mod ui;
mod update;

use audio::{Audio, Sfx};
use config::*;
use music::Tune;
use game::{Game, Mode, Status};
use macroquad::prelude::*;
use render::{EndAction, LevelAction, MenuAction, RecordsAction, Setting, SettingsAction};
use resume::Slot;
use save::SaveData;
use ui::Input;

enum Screen {
    Menu,
    LevelSelect { page: usize },
    Records,
    Awards,
    Help,
    /// The latest daily challenges.
    Week,
    Play {
        game: Box<Game>,
        recorded: bool,
        new_best: bool,
        paused: bool,
        /// `best_for` when this game started, to tell a new best from one
        /// that was already saved along the way.
        old_best: u32,
        /// `shots` when the unfinished game was last written to disk.
        kept: u32,
    },
}

/// The world page to show: the given level's world, or the newest unlocked one.
fn world_page(level: Option<usize>, unlocked: usize) -> usize {
    let i = level.unwrap_or(unlocked.saturating_sub(1));
    levels::all()[i.min(levels::all().len() - 1)].world
}

/// The calmer tune plays in Relaxed and from world 4 on.
fn tune_for(screen: &Screen) -> Tune {
    let world = match screen {
        Screen::LevelSelect { page } => *page,
        Screen::Play { game, .. } => match (game.mode, &game.level) {
            (Mode::Relaxed, _) => return Tune::Night,
            (Mode::Level(_), Some(level)) => level.world,
            _ => 0,
        },
        _ => 0,
    };
    if world >= 3 { Tune::Night } else { Tune::Day }
}

fn level_select_for(save: &SaveData, level: Option<usize>) -> Screen {
    Screen::LevelSelect { page: world_page(level, save.unlocked) }
}

fn play(mode: Mode, save: &SaveData) -> Screen {
    Screen::Play {
        game: Box::new(Game::new(mode)),
        recorded: false,
        new_best: false,
        paused: false,
        old_best: best_for(save, mode),
        kept: 0,
    }
}

/// Picks up the unfinished game of this mode if there is one, or starts afresh.
fn play_or_resume(mode: Mode, save: &SaveData) -> Screen {
    match resume::load(Slot::of(mode)).filter(|s| s.game.mode == mode) {
        Some(s) => Screen::Play {
            recorded: false,
            new_best: false,
            paused: mode == Mode::Rush, // so its clock waits until you're ready
            // A level's or daily's can't have changed since. (Version 0.7 kept a score here.)
            old_best: if matches!(mode, Mode::Level(_) | Mode::Daily(_)) { best_for(save, mode) } else { s.old_best },
            kept: s.game.shots,
            game: Box::new(s.game),
        },
        None => play(mode, save),
    }
}

/// What the menus say about unfinished games.
fn unfinished() -> render::Unfinished {
    render::Unfinished {
        endless: resume::load(Slot::Endless).map(|s| s.game.score),
        relaxed: resume::load(Slot::Relaxed).is_some(),
        level: resume::load(Slot::Level).and_then(|s| match s.game.mode {
            Mode::Level(i) => Some(i),
            _ => None,
        }),
        rush: resume::load(Slot::Rush).is_some(),
        daily: resume::load(Slot::Daily).is_some_and(|s| s.game.mode == Mode::Daily(daily::today())),
    }
}

/// The best score for this way to play, or for a level or a daily challenge,
/// the fewest shots it was won in (0 = none yet).
fn best_for(save: &SaveData, mode: Mode) -> u32 {
    match mode {
        Mode::Endless => save.endless_best,
        Mode::Relaxed => 0,
        Mode::Rush => save.rush_best,
        Mode::Level(i) => save.level_shots[i],
        Mode::Daily(day) if day == save.daily_day => save.daily_shots,
        Mode::Daily(_) => 0,
    }
}

/// How close a finished game came to the best one, if it did come close.
fn near_miss(g: &Game, best: u32) -> Option<String> {
    let s = |n| if n == 1 { "" } else { "s" };
    match g.mode {
        Mode::Endless | Mode::Rush => {
            let n = best.saturating_sub(g.score);
            (n > 0 && n <= g.score).then(|| format!("{} point{} short of your best", ui::grouped(n), s(n)))
        }
        Mode::Level(_) | Mode::Daily(_) if g.status == Status::Won && best > 0 => {
            let n = g.shots.saturating_sub(best);
            (n > 0).then(|| format!("Your best is {best} shot{}", s(best)))
        }
        _ => None,
    }
}

fn toggle_sound(audio: &mut Audio, save: &mut SaveData) {
    audio.muted = !audio.muted;
    save.muted = audio.muted;
    save.store();
}

fn toggle_music(audio: &mut Audio, save: &mut SaveData) {
    audio.music_on = !audio.music_on;
    save.music = audio.music_on;
    save.store();
}

/// Puts the saved settings into effect.
fn apply_settings(audio: &mut Audio, save: &SaveData) {
    let share = |level: u8| level as f32 / VOLUME_STEPS as f32;
    audio.muted = save.muted;
    audio.music_on = save.music;
    audio.sound_volume = share(save.sound_level);
    audio.music_volume = share(save.music_level);
    render::set_symbols(save.symbols);
    render::set_calm(save.calm);
    gfx::set_simple(save.simple);
}

/// One step louder or quieter. The quietest step is off, which keeps the level at 1.
fn step_volume(on: bool, level: u8, louder: bool) -> (bool, u8) {
    match (on, louder) {
        (false, true) => (true, 1),
        (false, false) => (false, level),
        (true, true) => (true, (level + 1).min(VOLUME_STEPS)),
        (true, false) => (level > 1, level.max(2) - 1),
    }
}

fn change(setting: Setting, audio: &mut Audio, save: &mut SaveData) {
    match setting {
        Setting::Music { louder } => (save.music, save.music_level) = step_volume(save.music, save.music_level, louder),
        Setting::Sound { louder } => {
            let (on, level) = step_volume(!save.muted, save.sound_level, louder);
            (save.muted, save.sound_level) = (!on, level);
        }
        Setting::Symbols => save.symbols = !save.symbols,
        Setting::Calm => save.calm = !save.calm,
        Setting::Simple => save.simple = !save.simple,
        Setting::Updates => {
            save.updates = !save.updates;
            if save.updates {
                update::check();
            }
        }
    }
    apply_settings(audio, save);
    save.store();
    audio.play(Sfx::Click);
}

/// Adds a game given up halfway to the totals, unless nothing was shot.
fn count_abandoned(save: &mut SaveData, g: &Game) {
    if g.shots > 0 {
        save.totals.add(g.tally);
    }
}

/// Stores a game's results so far. Returns whether it's a level's best win yet.
fn record(save: &mut SaveData, g: &Game) -> bool {
    let mut better = false;
    match g.mode {
        Mode::Endless => save.endless_best = save.endless_best.max(g.score),
        Mode::Relaxed => {}
        Mode::Rush => save.rush_best = save.rush_best.max(g.score),
        Mode::Level(i) => {
            if g.status == Status::Won {
                better = save.level_won(i, g.shots, g.score, g.rating);
            }
        }
        Mode::Daily(day) => {
            if g.status == Status::Won {
                save.daily_won(day, g.shots, g.score, g.rating);
            }
        }
    }
    save.store();
    better
}

fn window_conf() -> Conf {
    Conf {
        window_title: "MoBe Bubble Shooter".to_owned(),
        window_width: 540,
        window_height: if touch_mode() { 1170 } else { 810 }, // the preview has an S24's shape
        window_resizable: true,
        fullscreen: false, // miniquad's default is true on Android, where the app handles it itself
        sample_count: 4,
        platform: macroquad::miniquad::conf::Platform {
            // On a phone, draw only when asked: see platform::keep_drawing.
            blocking_event_loop: cfg!(target_os = "android"),
            ..Default::default()
        },
        // Title bar, taskbar and Alt-Tab icon (the .exe icon comes from build.rs).
        icon: Some(macroquad::miniquad::conf::Icon {
            small: *include_bytes!("../assets/icon/icon_16.rgba"),
            medium: *include_bytes!("../assets/icon/icon_32.rgba"),
            big: *include_bytes!("../assets/icon/icon_64.rgba"),
        }),
        ..Default::default()
    }
}

/// This frame's touches: real ones on a phone, the mouse in the preview.
fn raw_touches() -> Vec<(u64, TouchPhase, Vec2)> {
    if cfg!(target_os = "android") {
        return touches().into_iter().map(|t| (t.id, t.phase, t.position)).collect();
    }
    let phase = if is_mouse_button_pressed(MouseButton::Left) {
        TouchPhase::Started
    } else if is_mouse_button_released(MouseButton::Left) {
        TouchPhase::Ended
    } else if is_mouse_button_down(MouseButton::Left) {
        TouchPhase::Moved
    } else {
        return Vec::new();
    };
    vec![(0, phase, mouse_position().into())]
}

fn read_input(tracker: &mut touch::Tracker) -> Input {
    let l = layout();
    if !touch_mode() {
        let mouse = l.to_virtual(mouse_position().into());
        return Input {
            mouse,
            press: mouse,
            left: is_mouse_button_pressed(MouseButton::Left),
            right: is_mouse_button_pressed(MouseButton::Right),
            finger: None,
            keys: true,
        };
    }
    let touches: Vec<_> = raw_touches().into_iter().map(|(id, phase, p)| (id, phase, l.to_virtual(p))).collect();
    let finger = tracker.update(&touches);
    let nowhere = Vec2::splat(-10_000.0);
    Input {
        mouse: finger.map_or(nowhere, |f| f.pos),
        press: finger.map_or(nowhere, |f| f.start),
        left: finger.is_some_and(|f| f.released),
        right: false,
        finger,
        keys: true,
    }
}

/// Android starts the game here (miniquad calls it when the activity opens).
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn quad_main() {
    main();
}

#[macroquad::main(window_conf)]
async fn main() {
    macroquad::rand::srand(macroquad::miniquad::date::now() as u64);
    let mut save = SaveData::load(levels::all().len());
    let mut audio = Audio::load(save.muted, save.music).await;
    apply_settings(&mut audio, &save);
    let mut settings_open = false;
    // The level last lost, and how many times in a row.
    let mut losses = (usize::MAX, 0);
    // The daily result on show is on the clipboard.
    let mut copied = false;
    // 1 right after changing screens, falling to 0 as the new one fades in.
    let mut fade = 0.0;
    // Awards just earned, shown one after another, and how long the first has been up.
    let mut earned = awards::earned(&save);
    let mut news: Vec<&'static awards::Award> = Vec::new();
    let mut news_age = 0.0;
    let mut screen = Screen::Menu;
    let mut waiting = unfinished();
    let mut gfx = gfx::Gfx::new();
    let mut cursor_locked = false;
    let mut tracker = touch::Tracker::default();
    let mut last_mouse = Vec2::ZERO;
    platform::tidy_up();

    loop {
        // A slow device draws fewer frames, but the game keeps its speed.
        let dt = get_frame_time().min(LONGEST_FRAME);

        platform::keep_drawing();

        // Fit the virtual screen into the window, or fill the phone with it.
        let (sw, sh) = (screen_width(), screen_height());
        let l = if touch_mode() {
            let (top, bottom) = platform::insets();
            Layout::phone(sw, sh, top, bottom)
        } else {
            Layout::desktop(sw, sh)
        };
        set_layout(l);
        let px = gfx.begin(Rect::new(l.left, l.top, l.view.w * l.scale, l.view.h * l.scale));
        ui::set_scale(px);
        let mut post = gfx::PostFx::default();

        let real_input = read_input(&mut tracker);
        ui::begin_keys(real_input.mouse.distance(last_mouse) > 0.5);
        last_mouse = real_input.mouse;
        // While the settings are open, the screen behind them gets no input.
        let input = if settings_open { real_input.nothing() } else { real_input };
        // Android's Back button or swipe does what Esc does on a keyboard.
        let real_esc = is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Back);
        let esc = real_esc && !settings_open;
        let settings_were_open = settings_open;

        if is_key_pressed(KeyCode::M) {
            toggle_sound(&mut audio, &mut save);
        }
        if is_key_pressed(KeyCode::N) {
            toggle_music(&mut audio, &mut save);
        }
        let mut quiet = false;

        let focused = platform::focused();
        let mut want_lock = false;
        let mut next: Option<Screen> = None;
        if save.updates && matches!(screen, Screen::Menu) {
            update::check_now_and_then();
        }
        match &mut screen {
            Screen::Menu => match render::menu(&save, &waiting, &input) {
                _ if esc && touch_mode() => {
                    save::settle();
                    platform::leave()
                }
                Some(MenuAction::Endless) => {
                    audio.play(Sfx::Click);
                    next = Some(play_or_resume(Mode::Endless, &save));
                }
                Some(MenuAction::Relaxed) => {
                    audio.play(Sfx::Click);
                    next = Some(play_or_resume(Mode::Relaxed, &save));
                }
                Some(MenuAction::Rush) => {
                    audio.play(Sfx::Click);
                    next = Some(play_or_resume(Mode::Rush, &save));
                }
                Some(MenuAction::Levels) => {
                    audio.play(Sfx::Click);
                    next = Some(level_select_for(&save, waiting.level));
                }
                Some(MenuAction::Daily) => {
                    audio.play(Sfx::Click);
                    // Straight to today's, until it's done.
                    let today = daily::today();
                    let done = save.daily_day == today && !waiting.daily;
                    next = Some(if done { Screen::Week } else { play_or_resume(Mode::Daily(today), &save) });
                }
                Some(MenuAction::Records) => {
                    audio.play(Sfx::Click);
                    next = Some(Screen::Records);
                }
                Some(MenuAction::Help) => {
                    audio.play(Sfx::Click);
                    next = Some(Screen::Help);
                }
                Some(MenuAction::Settings) => {
                    audio.play(Sfx::Click);
                    settings_open = true;
                }
                Some(MenuAction::Update) => {
                    audio.play(Sfx::Click);
                    if update::go_ahead() {
                        return;
                    }
                }
                Some(MenuAction::Quit) => return save::settle(),
                None => {}
            },
            Screen::Records => match render::records(&save, &input) {
                Some(RecordsAction::Awards) => {
                    audio.play(Sfx::Click);
                    next = Some(Screen::Awards);
                }
                Some(RecordsAction::Back) => {
                    audio.play(Sfx::Click);
                    next = Some(Screen::Menu);
                }
                None if esc => next = Some(Screen::Menu),
                None => {}
            },
            Screen::Week => match render::week(&save, &input) {
                Some(render::WeekAction::Play(day)) => {
                    audio.play(Sfx::Click);
                    next = Some(play_or_resume(Mode::Daily(day), &save));
                }
                Some(render::WeekAction::Back) => {
                    audio.play(Sfx::Click);
                    next = Some(Screen::Menu);
                }
                None if esc => next = Some(Screen::Menu),
                None => {}
            },
            Screen::Help => {
                if render::help(&input) || esc {
                    audio.play(Sfx::Click);
                    next = Some(Screen::Menu);
                }
            }
            Screen::Awards => {
                if render::awards(&save, &input) || esc {
                    audio.play(Sfx::Click);
                    next = Some(Screen::Records);
                }
            }
            Screen::LevelSelect { page } => {
                match render::level_select(&save, &waiting, *page, &input) {
                    Some(LevelAction::Play(i)) => {
                        audio.play(Sfx::Click);
                        next = Some(play_or_resume(Mode::Level(i), &save));
                    }
                    Some(LevelAction::Page(p)) => {
                        audio.play(Sfx::Click);
                        *page = p;
                    }
                    Some(LevelAction::Back) => next = Some(Screen::Menu),
                    None => {}
                }
                if esc {
                    next = Some(Screen::Menu);
                }
            }
            Screen::Play { game, recorded, new_best, paused, old_best, kept } => {
                let mode = game.mode;
                let unlocked = save.unlocked;
                let back = move || match mode {
                    Mode::Daily(day) if day != daily::today() => Screen::Week,
                    Mode::Endless | Mode::Relaxed | Mode::Rush | Mode::Daily(_) => Screen::Menu,
                    Mode::Level(i) => Screen::LevelSelect { page: world_page(Some(i), unlocked) },
                };
                let playing = game.status == Status::Playing;
                let was_paused = *paused;
                if playing && !focused {
                    *paused = true; // Alt-Tab away pauses, so the click back can't fire a shot
                }
                let pause_tap = touch_mode() && input.left && !*paused && input.over(pause_button());
                if (esc || pause_tap) && playing {
                    *paused = !*paused;
                }

                if *paused {
                    game.release_touch();
                } else {
                    let before = game.score;
                    game.update(&input, &audio, dt);
                    if matches!(game.mode, Mode::Endless | Mode::Rush) && *old_best > 0 && before <= *old_best && game.score > *old_best {
                        game.fx.callout("New best!", ACCENT, 48.0);
                        audio.play(Sfx::Star);
                    }
                    // Save an Endless best as soon as it's beaten: a phone can
                    // close the app at any time without warning.
                    if game.mode == Mode::Endless && game.score > save.endless_best {
                        record(&mut save, game);
                    }
                }
                // Keep the unfinished game on disk: after each shot has landed,
                // and on pausing, which is also what leaving the app does.
                let shot_landed = game.shot.is_none() && game.shots != *kept;
                let just_paused = *paused && !was_paused && game.shot.is_none() && game.shots > 0;
                if game.status == Status::Playing && (shot_landed || just_paused) {
                    *kept = game.shots;
                    resume::store(game, *old_best);
                }
                if game.status != Status::Playing && !*recorded {
                    *recorded = true;
                    resume::forget(Slot::of(game.mode));
                    save.totals.add(game.tally);
                    let best_win = record(&mut save, game);
                    if let Mode::Level(i) = game.mode {
                        let before = if losses.0 == i { losses.1 } else { 0 };
                        losses = (i, if game.status == Status::Lost { before + 1 } else { 0 });
                    }
                    let counts = matches!(game.mode, Mode::Endless | Mode::Rush) || game.status == Status::Won;
                    // There's no best kept for an older daily to compare with.
                    let old_daily = matches!(game.mode, Mode::Daily(day) if day != save.daily_day);
                    let better = match game.mode {
                        Mode::Level(_) => best_win,
                        Mode::Daily(_) => *old_best == 0 || game.shots < *old_best,
                        _ => game.score > *old_best,
                    };
                    *new_best = counts && !old_daily && better;
                }
                post = render::draw_game(game, best_for(&save, game.mode));

                if *paused {
                    quiet = true;
                    match render::pause_overlay(&input) {
                        Some(render::PauseAction::Resume) => *paused = false,
                        Some(render::PauseAction::Restart) => {
                            audio.play(Sfx::Click);
                            count_abandoned(&mut save, game);
                            record(&mut save, game);
                            resume::forget(Slot::of(game.mode));
                            next = Some(play(game.mode, &save));
                        }
                        Some(render::PauseAction::Settings) => {
                            audio.play(Sfx::Click);
                            settings_open = true;
                        }
                        Some(render::PauseAction::Menu) => {
                            // Leaving a level or Rush gives it up. The rest wait for you.
                            if matches!(game.mode, Mode::Level(_) | Mode::Rush) {
                                resume::forget(Slot::of(game.mode));
                                count_abandoned(&mut save, game);
                            }
                            // Relaxed never ends, so what was cleared counts now.
                            if game.mode == Mode::Relaxed && game.shots > 0 && game.shot.is_none() {
                                save.totals.add(std::mem::take(&mut game.tally));
                                resume::store(game, 0);
                            }
                            record(&mut save, game);
                            next = Some(back());
                        }
                        None => {}
                    }
                } else if game.status != Status::Playing {
                    if game.end_timer > END_SCREEN_DELAY {
                        let can_skip = game.mode == Mode::Level(losses.0) && losses.1 >= LOSSES_TO_SKIP;
                        let short = near_miss(game, *old_best);
                        match render::end_overlay(game, *new_best, short, can_skip, copied, &input) {
                            Some(EndAction::Next) => {
                                if let Mode::Level(i) = game.mode {
                                    next = Some(play(Mode::Level(i + 1), &save));
                                }
                            }
                            Some(EndAction::Skip) => {
                                if let Mode::Level(i) = game.mode {
                                    save.unlocked = save.unlocked.max(i + 2);
                                    save.store();
                                    next = Some(play(Mode::Level(i + 1), &save));
                                }
                            }
                            Some(EndAction::Copy) => {
                                audio.play(Sfx::Click);
                                if let Mode::Daily(day) = game.mode {
                                    let text = daily::result_text(day, game.shots, game.rating);
                                    macroquad::miniquad::window::clipboard_set(&text);
                                    copied = true;
                                }
                            }
                            Some(EndAction::Retry) => next = Some(play(game.mode, &save)),
                            Some(EndAction::Menu) => next = Some(back()),
                            None => {}
                        }
                    }
                    if esc {
                        next = Some(back());
                    }
                }

                // Keep the cursor inside the window while actually playing,
                // so aiming never "lets go" at the window edge.
                want_lock = game.status == Status::Playing && !*paused && focused;
            }
        }
        if settings_were_open {
            match render::settings_overlay(&save, &real_input) {
                Some(SettingsAction::Change(s)) => change(s, &mut audio, &mut save),
                Some(SettingsAction::CheckForUpdate) => {
                    audio.play(Sfx::Click);
                    update::check();
                }
                Some(SettingsAction::Close) => {
                    audio.play(Sfx::Click);
                    settings_open = false;
                }
                None if real_esc => settings_open = false,
                None => {}
            }
        }
        if settings_open != settings_were_open {
            ui::reset_keys();
        }
        if let Some(s) = next {
            screen = s;
            copied = false;
            fade = 1.0;
            ui::reset_keys();
            if !matches!(screen, Screen::Play { .. }) {
                waiting = unfinished();
            }
            want_lock = false;
        }
        // Re-applied every frame while locked so it follows window moves/resizes.
        if want_lock || cursor_locked {
            platform::confine_cursor(want_lock);
        }
        cursor_locked = want_lock;

        let now = awards::earned(&save);
        if now != earned {
            news.extend(awards::ALL.iter().enumerate().filter(|&(i, _)| now[i] && !earned[i]).map(|(_, a)| a));
            earned = now;
        }
        if let Some(award) = news.first() {
            if news_age == 0.0 {
                audio.play(Sfx::Special);
            }
            news_age += dt;
            render::award_banner(award, news_age / AWARD_TIME);
            if news_age >= AWARD_TIME {
                news.remove(0);
                news_age = 0.0;
            }
        }
        if fade > 0.0 {
            render::fade_in(fade);
            fade -= dt / SCREEN_FADE;
        }
        audio.update(dt, quiet, tune_for(&screen)).await;
        gfx.end(&post);
        next_frame().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_goes_down_to_off_and_back_up() {
        assert_eq!(step_volume(true, 5, true), (true, 5));
        assert_eq!(step_volume(true, 2, false), (true, 1));
        assert_eq!(step_volume(true, 1, false), (false, 1));
        assert_eq!(step_volume(false, 1, false), (false, 1));
        assert_eq!(step_volume(false, 1, true), (true, 1));
    }
}
