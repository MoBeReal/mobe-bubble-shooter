// Run as a normal Windows app, without a console window behind the game.
#![windows_subsystem = "windows"]

//! MoBe Bubble Shooter.
//!
//! Controls: mouse to aim, left click to shoot, right click or Space to swap,
//! M to toggle sound, Esc to go back to the menu.

#[cfg(test)]
mod bot;
mod audio;
mod config;
mod effects;
mod game;
mod gfx;
mod grid;
mod levels;
mod platform;
mod render;
mod save;
mod ui;

use audio::{Audio, Sfx};
use config::*;
use game::{Game, Mode, Status};
use macroquad::prelude::*;
use render::{EndAction, LevelAction, MenuAction};
use save::SaveData;
use ui::Input;

enum Screen {
    Menu,
    LevelSelect { page: usize },
    Play { game: Box<Game>, recorded: bool, new_best: bool, paused: bool },
}

/// The world page to show: the given level's world, or the newest unlocked one.
fn world_page(level: Option<usize>, unlocked: usize) -> usize {
    let i = level.unwrap_or(unlocked.saturating_sub(1));
    levels::all()[i.min(levels::all().len() - 1)].world
}

fn level_select_for(save: &SaveData, level: Option<usize>) -> Screen {
    Screen::LevelSelect { page: world_page(level, save.unlocked) }
}

fn play(mode: Mode) -> Screen {
    Screen::Play { game: Box::new(Game::new(mode)), recorded: false, new_best: false, paused: false }
}

fn best_for(save: &SaveData, mode: Mode) -> u32 {
    match mode {
        Mode::Endless => save.endless_best,
        Mode::Level(i) => save.level_best[i],
    }
}

/// Stores a finished (or abandoned) game's results. Returns true on a new best.
fn record(save: &mut SaveData, g: &Game) -> bool {
    let new_best = match g.mode {
        Mode::Endless => {
            let better = g.score > save.endless_best;
            if better {
                save.endless_best = g.score;
            }
            better
        }
        Mode::Level(i) => {
            if g.status == Status::Won {
                save.unlocked = save.unlocked.max(i + 2).min(levels::all().len());
                save.level_stars[i] = save.level_stars[i].max(g.rating);
                let better = g.score > save.level_best[i];
                if better {
                    save.level_best[i] = g.score;
                }
                better
            } else {
                false
            }
        }
    };
    save.store();
    new_best
}

fn window_conf() -> Conf {
    Conf {
        window_title: "MoBe Bubble Shooter".to_owned(),
        window_width: 540,
        window_height: 810,
        window_resizable: true,
        sample_count: 4,
        // Title bar, taskbar and Alt-Tab icon (the .exe icon comes from build.rs).
        icon: Some(macroquad::miniquad::conf::Icon {
            small: *include_bytes!("../assets/icon/icon_16.rgba"),
            medium: *include_bytes!("../assets/icon/icon_32.rgba"),
            big: *include_bytes!("../assets/icon/icon_64.rgba"),
        }),
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    macroquad::rand::srand(macroquad::miniquad::date::now() as u64);
    let mut save = SaveData::load(levels::all().len());
    let mut audio = Audio::load(save.muted).await;
    let mut screen = Screen::Menu;
    let mut gfx = gfx::Gfx::new();
    let mut cursor_locked = false;

    loop {
        let dt = get_frame_time().min(1.0 / 30.0);

        // Fit the 480x720 virtual screen into the window, letterboxed.
        let (sw, sh) = (screen_width(), screen_height());
        let scale = (sw / VW).min(sh / VH);
        let (ox, oy) = ((sw - VW * scale) / 2.0, (sh - VH * scale) / 2.0);
        let px = gfx.begin(Rect::new(ox, oy, VW * scale, VH * scale));
        ui::set_scale(px);
        let mut post = gfx::PostFx::default();

        let (mx, my) = mouse_position();
        let input = Input {
            mouse: vec2((mx - ox) / scale, (my - oy) / scale),
            left: is_mouse_button_pressed(MouseButton::Left),
            right: is_mouse_button_pressed(MouseButton::Right),
        };

        if is_key_pressed(KeyCode::M) {
            audio.muted = !audio.muted;
            save.muted = audio.muted;
            save.store();
        }

        let focused = platform::focused();
        let mut want_lock = false;
        let mut next: Option<Screen> = None;
        match &mut screen {
            Screen::Menu => match render::menu(&save, audio.muted, &input) {
                Some(MenuAction::Endless) => {
                    audio.play(Sfx::Click);
                    next = Some(play(Mode::Endless));
                }
                Some(MenuAction::Levels) => {
                    audio.play(Sfx::Click);
                    next = Some(level_select_for(&save, None));
                }
                Some(MenuAction::Sound) => {
                    audio.muted = !audio.muted;
                    save.muted = audio.muted;
                    save.store();
                    audio.play(Sfx::Click);
                }
                Some(MenuAction::Quit) => return,
                None => {}
            },
            Screen::LevelSelect { page } => {
                match render::level_select(&save, *page, &input) {
                    Some(LevelAction::Play(i)) => {
                        audio.play(Sfx::Click);
                        next = Some(play(Mode::Level(i)));
                    }
                    Some(LevelAction::Page(p)) => {
                        audio.play(Sfx::Click);
                        *page = p;
                    }
                    Some(LevelAction::Back) => next = Some(Screen::Menu),
                    None => {}
                }
                if is_key_pressed(KeyCode::Escape) {
                    next = Some(Screen::Menu);
                }
            }
            Screen::Play { game, recorded, new_best, paused } => {
                let mode = game.mode;
                let unlocked = save.unlocked;
                let back = move || match mode {
                    Mode::Endless => Screen::Menu,
                    Mode::Level(i) => Screen::LevelSelect { page: world_page(Some(i), unlocked) },
                };
                let playing = game.status == Status::Playing;
                if playing && !focused {
                    *paused = true; // Alt-Tab away pauses, so the click back can't fire a shot
                }
                let esc = is_key_pressed(KeyCode::Escape);
                if esc && playing {
                    *paused = !*paused;
                }

                if !*paused {
                    game.update(&input, &audio, dt);
                }
                if game.status != Status::Playing && !*recorded {
                    *recorded = true;
                    *new_best = record(&mut save, game);
                }
                post = render::draw_game(game, best_for(&save, game.mode));

                if *paused {
                    match render::pause_overlay(&input) {
                        Some(render::PauseAction::Resume) => *paused = false,
                        Some(render::PauseAction::Menu) => {
                            record(&mut save, game);
                            next = Some(back());
                        }
                        None => {}
                    }
                } else if game.status != Status::Playing {
                    if game.end_timer > END_SCREEN_DELAY {
                        match render::end_overlay(game, *new_best, &input) {
                            Some(EndAction::Next) => {
                                if let Mode::Level(i) = game.mode {
                                    next = Some(play(Mode::Level(i + 1)));
                                }
                            }
                            Some(EndAction::Retry) => next = Some(play(game.mode)),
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
        if let Some(s) = next {
            screen = s;
            want_lock = false;
        }
        // Re-applied every frame while locked so it follows window moves/resizes.
        if want_lock || cursor_locked {
            platform::confine_cursor(want_lock);
        }
        cursor_locked = want_lock;

        gfx.end(&post);
        next_frame().await;
    }
}
