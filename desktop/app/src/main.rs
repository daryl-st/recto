//! Recto for the desktop.

mod awake;
mod bar;
mod bloom;
mod clock;
mod controls;
mod dates;
mod desk;
mod diary;
mod draw;
mod facts;
mod field;
mod fonts;
mod finder;
mod home;
mod icons;
mod keys;
mod librarian;
mod mark;
mod migration;
mod motion;
mod plates;
mod page;
mod picture;
mod preferences;
mod press;
mod rail;
mod quote;
mod reader;
mod reading;
mod scholar;
mod review;
mod settings;
mod shelf;
mod shortcuts;
mod speech;
mod strip;
mod study;
mod sync;
mod theme;
mod tiles;
mod voice;
mod window;
mod worker;

use std::path::PathBuf;

use gpui::{App, WindowBounds, WindowOptions, prelude::*, px, size};
use reader::Reader;
use window::Recto;
use settings::Settings;

static FONTS: [&[u8]; 32] = [
    include_bytes!("../fonts/literata.ttf"),
    include_bytes!("../fonts/literata-bold.ttf"),
    include_bytes!("../fonts/literata-italic.ttf"),
    include_bytes!("../fonts/literata-italic-bold.ttf"),
    include_bytes!("../fonts/atkinson.ttf"),
    include_bytes!("../fonts/atkinson-bold.ttf"),
    include_bytes!("../fonts/atkinson-italic.ttf"),
    include_bytes!("../fonts/atkinson-italic-bold.ttf"),
    include_bytes!("../fonts/newsreader.ttf"),
    include_bytes!("../fonts/newsreader-bold.ttf"),
    include_bytes!("../fonts/newsreader-italic.ttf"),
    include_bytes!("../fonts/newsreader-italic-bold.ttf"),
    include_bytes!("../fonts/ebgaramond.ttf"),
    include_bytes!("../fonts/ebgaramond-bold.ttf"),
    include_bytes!("../fonts/ebgaramond-italic.ttf"),
    include_bytes!("../fonts/ebgaramond-italic-bold.ttf"),
    include_bytes!("../fonts/crimsonpro.ttf"),
    include_bytes!("../fonts/crimsonpro-bold.ttf"),
    include_bytes!("../fonts/crimsonpro-italic.ttf"),
    include_bytes!("../fonts/crimsonpro-italic-bold.ttf"),
    include_bytes!("../fonts/vollkorn.ttf"),
    include_bytes!("../fonts/vollkorn-bold.ttf"),
    include_bytes!("../fonts/vollkorn-italic.ttf"),
    include_bytes!("../fonts/vollkorn-italic-bold.ttf"),
    include_bytes!("../fonts/hankengrotesk.ttf"),
    include_bytes!("../fonts/hankengrotesk-bold.ttf"),
    include_bytes!("../fonts/hankengrotesk-italic.ttf"),
    include_bytes!("../fonts/hankengrotesk-italic-bold.ttf"),
    include_bytes!("../fonts/alegreyasans.ttf"),
    include_bytes!("../fonts/alegreyasans-bold.ttf"),
    include_bytes!("../fonts/alegreyasans-italic.ttf"),
    include_bytes!("../fonts/alegreyasans-italic-bold.ttf"),
];

/// Tells how long it took until a page was on the screen, if `RECTO_PERF` is set.
fn report(what: &str) {
    if std::env::var_os("RECTO_PERF").is_none() {
        return;
    }
    let read = |path| std::fs::read_to_string(path).unwrap_or_default();
    let stat = read("/proc/self/stat");
    let ticks: Option<f64> = stat.rsplit(')').next().and_then(|s| s.split_whitespace().nth(19)).and_then(|v| v.parse().ok());
    let uptime: Option<f64> = read("/proc/uptime").split_whitespace().next().and_then(|v| v.parse().ok());
    if let (Some(ticks), Some(uptime)) = (ticks, uptime) {
        eprintln!("{what}: {:.0} ms after start", (uptime - ticks / 100.0) * 1e3);
    }
}

/// Scrolls the desk down without a stop and tells how long the frames took.
#[cfg(feature = "drive")]
fn measure_desk(frames: usize, mut times: Vec<std::time::Instant>, window: &mut gpui::Window, cx: &mut gpui::Context<Recto>) {
    times.push(std::time::Instant::now());
    if times.len() > frames {
        tell_frames(&times);
        return;
    }
    cx.on_next_frame(window, move |_, window, cx| {
        let position = window.viewport_size().center();
        window.defer(cx, move |window, cx| {
            let delta = gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-60.0)));
            let event = gpui::ScrollEvent { position, delta, ..Default::default() };
            window.dispatch_event(gpui::PlatformInput::Scroll(event), cx);
        });
        cx.notify();
        measure_desk(frames, times, window, cx);
    });
}

#[cfg(feature = "drive")]
fn tell_frames(times: &[std::time::Instant]) {
    let mut took: Vec<f32> = times.windows(2).map(|t| (t[1] - t[0]).as_secs_f32() * 1e3).collect();
    took.sort_by(f32::total_cmp);
    let at = |share: f32| took[((took.len() - 1) as f32 * share) as usize];
    let slow = took.iter().filter(|t| **t > 25.0).count();
    eprintln!("frames: {} median {:.1} 95% {:.1} worst {:.1} ms, {slow} over 25 ms", took.len(), at(0.5), at(0.95), at(1.0));
}

/// Turns a page every 15 frames and tells how long the frames took.
#[cfg(feature = "drive")]
fn measure(frames: usize, mut times: Vec<std::time::Instant>, window: &mut gpui::Window, cx: &mut gpui::Context<Recto>) {
    times.push(std::time::Instant::now());
    if times.len() <= frames {
        cx.on_next_frame(window, move |recto, window, cx| {
            if times.len().is_multiple_of(15) {
                recto.reader.update(cx, |reader, cx| reader.turn(true, cx));
            }
            cx.notify();
            measure(frames, times, window, cx);
        });
        return;
    }
    tell_frames(&times);
    cx.quit();
}

/// Plays steps such as `right c click:300:200 wait`, a third of a second apart.
#[cfg(feature = "drive")]
fn drive(window: &mut gpui::Window, cx: &mut gpui::Context<Recto>) {
    let steps = std::env::var("RECTO_DRIVE").unwrap_or_default();
    cx.spawn_in(window, async move |this, cx| {
        for step in steps.split_whitespace().map(str::to_owned) {
            cx.background_executor().timer(std::time::Duration::from_millis(330)).await;
            let done = this.update_in(cx, move |recto, window, cx| {
                let number = |text: &str| px(text.parse().unwrap_or(0.0));
                let parts: Vec<&str> = step.split(':').collect();
                // Later, as the reader itself is busy with this step.
                match parts[..] {
                    ["wait"] => {}
                    // Underscores stand for spaces.
                    ["type", text] => {
                        for letter in text.replace('_', " ").chars() {
                            let key = gpui::Keystroke { key: letter.to_string(), key_char: Some(letter.to_string()), ..Default::default() };
                            window.defer(cx, move |window, cx| _ = window.dispatch_keystroke(key, cx));
                        }
                    }
                    ["right-click", x, y] => {
                        let position = gpui::point(number(x), number(y));
                        window.defer(cx, move |window, cx| {
                            let down = gpui::MouseDownEvent { position, click_count: 1, button: gpui::MouseButton::Right, ..Default::default() };
                            window.dispatch_event(gpui::PlatformInput::MouseDown(down), cx);
                        });
                    }
                    ["wheel", notches] => {
                        let delta = gpui::ScrollDelta::Lines(gpui::point(0.0, notches.parse().unwrap_or(0.0)));
                        let position = window.viewport_size().center();
                        window.defer(cx, move |window, cx| {
                            let event = gpui::ScrollEvent { position, delta, ..Default::default() };
                            window.dispatch_event(gpui::PlatformInput::Scroll(event), cx);
                        });
                    }
                    // Pinches with two fingers, by a share of the size.
                    ["pinch", by, x, y] => {
                        let (delta, position) = (by.parse().unwrap_or(0.0), gpui::point(number(x), number(y)));
                        window.defer(cx, move |window, cx| {
                            let event = gpui::PinchEvent { position, delta, phase: gpui::TouchPhase::Moved, ..Default::default() };
                            window.dispatch_event(gpui::PlatformInput::Pinch(event), cx);
                        });
                    }
                    ["pad", by] => {
                        let by = number(by);
                        let position = window.viewport_size().center();
                        window.defer(cx, move |window, cx| {
                            use gpui::TouchPhase::{Ended, Moved, Started};
                            for (touch_phase, y) in [(Started, px(0.0)), (Moved, by), (Ended, px(0.0))] {
                                let delta = gpui::ScrollDelta::Pixels(gpui::point(px(0.0), y));
                                let event = gpui::ScrollEvent { position, delta, touch_phase, ..Default::default() };
                                window.dispatch_event(gpui::PlatformInput::Scroll(event), cx);
                            }
                        });
                    }
                    ["scrolls", count] => measure_desk(count.parse().unwrap_or(0), Vec::new(), window, cx),
                    ["turns", count] => measure(count.parse().unwrap_or(0), Vec::new(), window, cx),
                    ["backup", path] => recto.with_file(path.into(), false, cx),
                    ["restore", path] => recto.with_file(path.into(), true, cx),
                    ["font", path] => recto.add_fonts(&[path.into()], cx),
                    ["bring", path] => recto.bring(path.into()),
                    ["open", path] => recto.open(path.into(), cx),
                    ["click", x, y] => {
                        let position = gpui::point(number(x), number(y));
                        window.defer(cx, move |window, cx| {
                            let down = gpui::MouseDownEvent { position, click_count: 1, ..Default::default() };
                            window.dispatch_event(gpui::PlatformInput::MouseDown(down), cx);
                            let up = gpui::MouseUpEvent { position, click_count: 1, ..Default::default() };
                            window.dispatch_event(gpui::PlatformInput::MouseUp(up), cx);
                        });
                    }
                    // Presses, moves and lets go; `clicks` as in a double click.
                    ["drag", x, y, to_x, to_y] | ["drag", x, y, to_x, to_y, _] => {
                        let (from, to) = (gpui::point(number(x), number(y)), gpui::point(number(to_x), number(to_y)));
                        let click_count = parts.get(5).and_then(|n| n.parse().ok()).unwrap_or(1);
                        window.defer(cx, move |window, cx| {
                            let down = gpui::MouseDownEvent { position: from, click_count, ..Default::default() };
                            window.dispatch_event(gpui::PlatformInput::MouseDown(down), cx);
                            let event = gpui::MouseMoveEvent { position: to, pressed_button: Some(gpui::MouseButton::Left), ..Default::default() };
                            window.dispatch_event(gpui::PlatformInput::MouseMove(event), cx);
                            let up = gpui::MouseUpEvent { position: to, click_count, ..Default::default() };
                            window.dispatch_event(gpui::PlatformInput::MouseUp(up), cx);
                        });
                    }
                    ["move", x, y] => {
                        let position = gpui::point(number(x), number(y));
                        window.defer(cx, move |window, cx| {
                            let event = gpui::MouseMoveEvent { position, ..Default::default() };
                            window.dispatch_event(gpui::PlatformInput::MouseMove(event), cx);
                        });
                    }
                    _ => {
                        if let Ok(key) = gpui::Keystroke::parse(step.clone().leak()) {
                            window.defer(cx, move |window, cx| {
                                window.dispatch_keystroke(key.clone(), cx);
                                // A button is pressed when the key is let go.
                                window.dispatch_event(gpui::PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke: key }), cx);
                            });
                        }
                    }
                }
            });
            if done.is_err() {
                break;
            }
        }
    })
    .detach();
}

fn main() {
    let folder = settings::data_folder();
    let library = folder.join("library.db");
    let asked_for = std::env::args_os().nth(1).map(PathBuf::from);
    let enters = asked_for.is_some();
    // Also brings the library up to date, before several threads use it.
    let last = worker::last_read(&library);
    let path = asked_for.or(last);
    let settings_path = folder.join("settings.json");
    fonts::load(&settings::fonts_folder());
    let settings = Settings::load(&settings_path);
    let library_path = library.clone();
    let (errands, news) = librarian::start(library.clone(), folder.join("covers"));
    let drawing = tiles::Drawing::default();
    let (asks, answers) = worker::start(library, &FONTS, errands.clone(), drawing.clone());
    let (questions, replies) = scholar::start(library_path.clone(), folder.join("search.db"));
    if let Some(path) = path {
        window::ask_early(&asks, path, enters);
    }
    gpui_platform::application().with_assets(icons::Icons).run(move |cx: &mut App| {
        cx.text_system().add_fonts(FONTS.iter().map(|font| (*font).into()).collect()).expect("the bundled fonts are sound");
        // Only for showing their names; pages are drawn from the files.
        _ = cx.text_system().add_fonts(fonts::files().into_iter().map(Into::into).collect());
        let options = WindowOptions {
            app_id: Some(settings::ID.into()),
            window_bounds: Some(WindowBounds::Windowed(gpui::Bounds::centered(None, size(px(1180.0), px(820.0)), cx))),
            window_min_size: Some(size(px(320.0), px(280.0))),
            ..WindowOptions::default()
        };
        let opening = cx.open_window(options, move |window, cx| {
            window.set_window_title(settings::NAME);
            window.observe_window_appearance(|window, _| window.refresh()).detach();
            let reader = cx.new(|cx| Reader::new(asks, drawing, questions.clone(), settings, settings_path, cx));
            cx.new(|cx| {
                let recto = Recto::new(reader, library_path, errands, questions, enters, window, cx);
                // Closing the window lets go of it before the app quits, so
                // that both have to save.
                cx.on_release(|recto: &mut Recto, cx| recto.finish(cx)).detach();
                cx.on_app_quit(|recto: &mut Recto, cx| {
                    recto.finish(cx);
                    async {}
                })
                .detach();
                cx.spawn_in(window, async move |this, cx| {
                    while let Ok(answer) = answers.recv().await {
                        if this.update_in(cx, |recto: &mut Recto, window, cx| recto.hear(answer, window, cx)).is_err() {
                            break;
                        }
                    }
                })
                .detach();
                cx.spawn_in(window, async move |this, cx| {
                    while let Ok(news) = news.recv().await {
                        if this.update_in(cx, |recto: &mut Recto, window, cx| recto.learn(news, window, cx)).is_err() {
                            break;
                        }
                    }
                })
                .detach();
                cx.spawn_in(window, async move |this, cx| {
                    while let Ok(reply) = replies.recv().await {
                        if this.update_in(cx, |recto: &mut Recto, _, cx| recto.learned(reply, cx)).is_err() {
                            break;
                        }
                    }
                })
                .detach();
                #[cfg(feature = "drive")]
                drive(window, cx);
                recto
            })
        });
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.spawn(async move |cx| match opening.await {
            Ok(_) => cx.update(|cx| cx.activate(true)),
            Err(error) => {
                eprintln!("recto: no window: {error:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}
