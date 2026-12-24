//! The window: the desk or the book, one at a time, and what lies over both.

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use gpui::{Context, Entity, ExternalPaths, KeyDownEvent, PathPromptOptions, Render, Window, div, prelude::*, px};

use crate::finder::{Action, Finder};
use crate::home::{Home, Wish};
use crate::librarian::{Errand, News};
use crate::motion::Glide;
use crate::reader::{Leave, Reader};
use crate::settings::FAMILIES;
use crate::theme::{color, palette};
use crate::worker::{Answer, Ask};

/// Folders are looked through again when the window is come back to.
const STALE: Duration = Duration::from_secs(30);

pub struct Recto {
    pub reader: Entity<Reader>,
    pub home: Entity<Home>,
    finder: Option<Entity<Finder>>,
    errands: Sender<Errand>,
    is_reading: bool,
    /// Show the next book that opens, rather than just have it ready.
    enters: bool,
    coming: Glide,
    message: Option<String>,
    looked: Instant,
}

impl Recto {
    pub fn new(reader: Entity<Reader>, errands: Sender<Errand>, enters: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let home = cx.new(|cx| Home::new(reader.clone(), errands.clone(), cx));
        cx.subscribe_in(&reader, window, |this, _, _: &Leave, window, cx| this.go_home(window, cx)).detach();
        cx.subscribe_in(&home, window, |this, _, wish: &Wish, window, cx| match wish {
            Wish::Open(book) => this.open_known(book.id, book.uri.clone().into(), window, cx),
            Wish::GoOn => this.go_on(window, cx),
            Wish::PickFile => this.pick(false, cx),
            Wish::PickFolder => this.pick(true, cx),
        })
        .detach();
        cx.observe_window_activation(window, |this, window, _| {
            if window.is_window_active() && this.looked.elapsed() > STALE {
                this.look();
            }
        })
        .detach();
        let mut this =
            Self { reader, home, finder: None, errands, is_reading: enters, enters, coming: Glide::still(1.0), message: None, looked: Instant::now() };
        this.look();
        this.focus(window, cx);
        this
    }

    fn look(&mut self) {
        self.looked = Instant::now();
        _ = self.errands.send(Errand::Scan);
    }

    fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = if self.is_reading { self.reader.read(cx).focus.clone() } else { self.home.read(cx).focus.clone() };
        window.focus(&focus, cx);
    }

    fn turn_to(&mut self, reading: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_reading != reading {
            self.is_reading = reading;
            self.coming = Glide::still(0.0);
            self.coming.toward(1.0, !cx.reduce_motion());
        }
        self.focus(window, cx);
        cx.notify();
    }

    pub fn go_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reader.read(cx).settle();
        window.set_window_title("Recto");
        self.home.update(cx, Home::come);
        self.turn_to(false, window, cx);
    }

    fn go_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let home = self.home.clone();
        let current = home.update(cx, |home, cx| home.current(cx).map(|index| home.library.books[index].clone()));
        if let Some(book) = current {
            self.open_known(book.id, book.uri.into(), window, cx);
        }
    }

    fn open_known(&mut self, id: i64, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.reader.read(cx).reading().is_some_and(|(open, _)| open == id) {
            self.reader.read(cx).name_window(window);
            self.turn_to(true, window, cx);
        } else {
            self.open(path, cx);
        }
    }

    pub fn open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.message = None;
        if path.is_dir() {
            _ = self.errands.send(Errand::AddFolder(path));
        } else {
            self.enters = true;
            self.reader.update(cx, |reader, _| reader.open(path));
        }
        cx.notify();
    }

    fn pick(&mut self, folder: bool, cx: &mut Context<Self>) {
        let prompt = Some(if folder { "Add" } else { "Open" }.into());
        let chosen = cx.prompt_for_paths(PathPromptOptions { files: !folder, directories: folder, multiple: false, prompt });
        cx.spawn(async move |this, cx| {
            let answer = chosen.await;
            _ = this.update(cx, |this, cx| {
                match answer {
                    Ok(Ok(Some(paths))) => paths.into_iter().next().into_iter().for_each(|path| this.open(path, cx)),
                    Ok(Err(error)) => this.message = Some(format!("The file chooser did not open: {error}")),
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn hear(&mut self, answer: Answer, window: &mut Window, cx: &mut Context<Self>) {
        match answer {
            Answer::Failed(message) => {
                // What was only to be ready is not missed until it is wanted.
                if std::mem::take(&mut self.enters) {
                    self.message = Some(message);
                    if self.reader.read(cx).reading().is_none() {
                        self.turn_to(false, window, cx);
                    }
                }
            }
            Answer::Passage(page) => self.home.update(cx, |home, cx| home.passage_came(page, cx)),
            answer => {
                let opened = matches!(answer, Answer::Opened(_));
                self.reader.update(cx, |reader, cx| reader.hear(answer, window, cx));
                if opened {
                    _ = self.errands.send(Errand::Refresh);
                    if std::mem::take(&mut self.enters) {
                        self.reader.read(cx).name_window(window);
                        self.turn_to(true, window, cx);
                    }
                }
            }
        }
        cx.notify();
    }

    pub fn learn(&mut self, news: News, window: &mut Window, cx: &mut Context<Self>) {
        match news {
            News::Library(library) => self.home.update(cx, |home, cx| home.know(library, cx)),
            News::Cover(book, width, cover) => self.home.update(cx, |home, cx| home.cover_came(book, width, cover, window, cx)),
            News::Status(status) => self.home.update(cx, |home, cx| {
                home.status = status;
                cx.notify();
            }),
            News::Problem(problem) => self.message = Some(problem),
        }
        cx.notify();
    }

    fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.finder.take().is_some() {
            return self.focus(window, cx);
        }
        let colors = palette(&self.reader.read(cx).settings.theme, window.appearance());
        let books = self.home.read(cx).library.books.clone();
        let toc = if self.is_reading { self.reader.read(cx).toc().to_vec() } else { Vec::new() };
        let finder = cx.new(|cx| Finder::new(books, toc, colors, cx));
        let focus = finder.read(cx).field.read(cx).focus.clone();
        window.focus(&focus, cx);
        cx.subscribe_in(&finder, window, |this, _, action: &Action, window, cx| {
            this.finder = None;
            this.focus(window, cx);
            this.act(action, window, cx);
            cx.notify();
        })
        .detach();
        self.finder = Some(finder);
    }

    fn act(&mut self, action: &Action, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            Action::Close => {}
            Action::Book(id, uri) => self.open_known(*id, uri.into(), window, cx),
            Action::Chapter(chapter, anchor) => self.reader.update(cx, |reader, cx| reader.jump_to_entry(*chapter, anchor.as_deref(), cx)),
            Action::Desk => self.go_home(window, cx),
            Action::PickFile => self.pick(false, cx),
            Action::PickFolder => self.pick(true, cx),
            Action::Look => self.look(),
            Action::Theme(name) => self.reader.update(cx, |reader, cx| reader.change(cx, |settings| settings.theme = (*name).into())),
            Action::Scroll => self.reader.update(cx, |reader, cx| reader.change(cx, |settings| settings.scroll = !settings.scroll)),
            Action::Fullscreen => window.toggle_fullscreen(),
            Action::Quit => window.remove_window(),
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if self.message.take().is_some() {
            cx.notify();
            if key == "escape" {
                return cx.stop_propagation();
            }
        }
        let is_typing = self.finder.is_some() && key != "k";
        match key {
            _ if is_typing => return,
            "k" if event.keystroke.modifiers.control => self.find(window, cx),
            "o" if event.keystroke.modifiers.control => self.pick(false, cx),
            "q" | "w" if event.keystroke.modifiers.control => window.remove_window(),
            "f11" => window.toggle_fullscreen(),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for Recto {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = palette(&self.reader.read(cx).settings.theme, window.appearance());
        let now = Instant::now();
        if !self.coming.is_done(now) {
            window.request_animation_frame();
        }
        let view = if self.is_reading { self.reader.clone().into_any_element() } else { self.home.clone().into_any_element() };
        div().size_full().relative().bg(color(colors.surface)).text_color(color(colors.ink)).font_family(FAMILIES[1].1)
            .capture_key_down(cx.listener(Self::key))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                paths.paths().first().cloned().into_iter().for_each(|path| this.open(path, cx));
            }))
            .child(div().size_full().opacity(self.coming.at(now)).child(view))
            .children(self.message.clone().map(|text| {
                div().absolute().bottom(px(48.0)).left_0().right_0().flex().justify_center().px(px(20.0)).child(
                    div().id("message").max_w(px(520.0)).px(px(18.0)).py(px(12.0)).rounded(px(8.0)).bg(color(colors.ink))
                        .text_color(color(colors.paper)).text_size(px(14.0)).child(text)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.message = None;
                            cx.notify();
                        })),
                )
            }))
            .children(self.finder.clone())
    }
}

/// Asks for a book before the window is there, so that both are ready together.
pub fn ask_early(asks: &Sender<Ask>, path: PathBuf) {
    _ = asks.send(Ask::Open(path));
}
