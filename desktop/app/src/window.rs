//! The window: the desk or the book, one at a time, and what lies over both.

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use gpui::{Context, Entity, ExternalPaths, KeyDownEvent, PathPromptOptions, Render, Window, div, prelude::*, px, relative};

use crate::field::{Field, Typed};
use crate::finder::{Action, Finder};
use crate::home::{Home, Wish};
use crate::librarian::{Errand, News};
use crate::motion::Glide;
use crate::reader::{Leave, Reader};
use crate::scholar::{Question, Reply};
use crate::settings::FAMILIES;
use crate::study::{self, Study, Subject, Turn};
use crate::theme::{color, palette};
use crate::worker::{Answer, Ask, Place};

/// Folders are looked through again when the window is come back to.
const STALE: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq)]
enum View {
    Desk,
    Book,
    Study,
}

/// A book that waits for its password.
struct Locked {
    path: PathBuf,
    wrong: bool,
    field: Entity<Field>,
}

pub struct Recto {
    locked: Option<Locked>,
    pub reader: Entity<Reader>,
    pub home: Entity<Home>,
    study: Entity<Study>,
    finder: Option<Entity<Finder>>,
    errands: Sender<Errand>,
    questions: Sender<Question>,
    view: View,
    /// Where Escape in the book leads.
    came_from: View,
    /// Show the next book that opens, rather than just have it ready.
    enters: bool,
    coming: Glide,
    message: Option<String>,
    looked: Instant,
}

impl Recto {
    pub fn new(reader: Entity<Reader>, errands: Sender<Errand>, questions: Sender<Question>, enters: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let home = cx.new(|cx| Home::new(reader.clone(), errands.clone(), cx));
        cx.subscribe_in(&reader, window, |this, _, _: &Leave, window, cx| this.leave_book(window, cx)).detach();
        cx.subscribe_in(&home, window, |this, _, wish: &Wish, window, cx| match wish {
            Wish::Open(book) => this.open_known(book.id, book.uri.clone().into(), window, cx),
            Wish::GoOn => this.go_on(window, cx),
            Wish::Study(subject) => this.go_study(*subject, None, window, cx),
            Wish::PickFile => this.pick(false, cx),
            Wish::PickFolder => this.pick(true, cx),
        })
        .detach();
        let study = cx.new(|cx| Study::new(reader.clone(), errands.clone(), questions.clone(), cx));
        cx.subscribe_in(&study, window, |this, _, turn: &Turn, window, cx| match turn {
            Turn::Open { book, place, text } => this.open_place(*book, *place, text, window, cx),
            Turn::Export(text) => this.export(text.clone(), cx),
            Turn::Leave => this.show_desk(window, cx),
        })
        .detach();
        cx.observe_window_activation(window, |this, window, _| {
            if window.is_window_active() && this.looked.elapsed() > STALE {
                this.look();
            }
        })
        .detach();
        let mut this =
            Self {
            reader,
            home,
            study,
            finder: None,
            locked: None,
            errands,
            questions,
            view: if enters { View::Book } else { View::Desk },
            came_from: View::Desk,
            enters,
            coming: Glide::still(1.0), message: None, looked: Instant::now() };
        this.look();
        this.focus(window, cx);
        this
    }

    fn look(&mut self) {
        self.looked = Instant::now();
        _ = self.errands.send(Errand::Scan);
    }

    fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = match self.view {
            View::Book => self.reader.read(cx).focus.clone(),
            View::Desk => self.home.read(cx).focus.clone(),
            View::Study => return self.study.update(cx, |study, cx| study.focus(window, cx)),
        };
        window.focus(&focus, cx);
    }

    fn turn_to(&mut self, view: View, window: &mut Window, cx: &mut Context<Self>) {
        if self.view != view {
            if view == View::Book {
                self.came_from = self.view;
            } else if self.view == View::Book {
                self.reader.update(cx, |reader, cx| reader.settle(cx));
            }
            self.view = view;
            self.coming = Glide::still(0.0);
            self.coming.toward(1.0, !cx.reduce_motion());
        }
        self.focus(window, cx);
        cx.notify();
    }

    fn leave_book(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Back to the notes or places found, if that is where it began.
        if self.came_from == View::Study {
            let subject = self.study.read(cx).subject;
            if subject == Subject::Notes {
                return self.go_study(subject, None, window, cx);
            }
            window.set_window_title("Recto");
            return self.turn_to(View::Study, window, cx);
        }
        self.show_desk(window, cx);
    }

    pub fn show_desk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.set_window_title("Recto");
        self.home.update(cx, Home::come);
        self.turn_to(View::Desk, window, cx);
    }

    fn go_study(&mut self, subject: Subject, text: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        window.set_window_title("Recto");
        // A mark made a moment ago is saved before the notes are read.
        self.turn_to(View::Study, window, cx);
        let books = self.home.read(cx).library.books.clone();
        self.study.update(cx, |study, cx| study.come(subject, text, books, window, cx));
    }

    fn open_place(&mut self, id: i64, place: Place, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.message = None;
        if self.reader.read(cx).reading().is_some_and(|(open, _)| open == id) {
            self.reader.update(cx, |reader, cx| reader.show_place(place, text, cx));
            self.reader.read(cx).name_window(window);
            return self.turn_to(View::Book, window, cx);
        }
        let path = self.home.read(cx).library.books.iter().find(|book| book.id == id).map(|book| PathBuf::from(&book.uri));
        if let Some(path) = path {
            self.enters = true;
            self.reader.update(cx, |reader, cx| reader.open_at(path, place, text, cx));
        }
    }

    fn export(&mut self, text: String, cx: &mut Context<Self>) {
        let home = std::env::home_dir().unwrap_or_default();
        let documents = Some(home.join("Documents")).filter(|folder| folder.is_dir()).unwrap_or(home);
        let chosen = cx.prompt_for_new_path(&documents, Some("Recto notes.md"));
        cx.spawn(async move |this, cx| {
            let said = match chosen.await {
                Ok(Ok(Some(path))) => study::write(path, &text).err(),
                Ok(Err(error)) => Some(format!("The file chooser did not open: {error}")),
                _ => None,
            };
            _ = this.update(cx, |this, cx| {
                this.message = said;
                cx.notify();
            });
        })
        .detach();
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
            self.turn_to(View::Book, window, cx);
        } else {
            self.open(path, cx);
        }
    }

    pub fn open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.message = None;
        self.locked = None;
        if path.is_dir() {
            _ = self.errands.send(Errand::AddFolder(path));
        } else {
            self.enters = true;
            self.reader.update(cx, |reader, cx| reader.open(path, cx));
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
                        self.turn_to(View::Desk, window, cx);
                    }
                }
            }
            Answer::Locked { path, wrong } => {
                // One that was only to be ready asks when it is wanted.
                if self.enters {
                    self.ask_password(path, wrong, window, cx);
                }
            }
            Answer::Passage(page) => self.home.update(cx, |home, cx| home.passage_came(page, cx)),
            answer => {
                let opened = matches!(answer, Answer::Opened(_));
                self.reader.update(cx, |reader, cx| reader.hear(answer, window, cx));
                if opened {
                    self.locked = None;
                    _ = self.errands.send(Errand::Refresh);
                    if std::mem::take(&mut self.enters) {
                        self.reader.read(cx).name_window(window);
                        self.turn_to(View::Book, window, cx);
                    }
                }
            }
        }
        cx.notify();
    }

    fn ask_password(&mut self, path: PathBuf, wrong: bool, window: &mut Window, cx: &mut Context<Self>) {
        let colors = palette(&self.reader.read(cx).settings.theme, window.appearance());
        let field = cx.new(|cx| Field::new("Password", colors, cx).secret());
        window.focus(&field.read(cx).focus.clone(), cx);
        cx.subscribe(&field, |this, field, typed: &Typed, cx| {
            let text = field.read(cx).text.clone();
            if matches!(typed, Typed::Done) && !text.is_empty()
                && let Some(locked) = &this.locked
            {
                this.reader.read(cx).unlock(locked.path.clone(), Some(text));
            }
        })
        .detach();
        self.locked = Some(Locked { path, wrong, field });
    }

    /// Gives up on a locked book.
    fn leave_locked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.locked, self.enters) = (None, false);
        if self.view == View::Book && self.reader.read(cx).reading().is_none() {
            return self.show_desk(window, cx);
        }
        self.focus(window, cx);
        cx.notify();
    }

    pub fn learned(&mut self, reply: Reply, cx: &mut Context<Self>) {
        match reply {
            Reply::FoundIn { number, book, hits, count } => self.study.update(cx, |study, cx| study.found(number, book, hits, count, cx)),
            Reply::LookedEverywhere { number } => self.study.update(cx, |study, cx| study.looked_everywhere(number, cx)),
            reply => self.reader.update(cx, |reader, cx| reader.learned(reply, cx)),
        }
    }

    pub fn learn(&mut self, news: News, window: &mut Window, cx: &mut Context<Self>) {
        match news {
            News::Library(library) => {
                self.home.update(cx, |home, cx| home.know(library, cx));
                _ = self.questions.send(Question::CatchUp);
                // A mark made just before may only be saved now.
                if self.view == View::Study {
                    _ = self.errands.send(Errand::Marks);
                }
            }
            News::Marks(marked) => {
                // One may have been removed from the book that is open.
                self.reader.read(cx).marks_changed();
                self.study.update(cx, |study, cx| study.know_marks(marked, cx));
            }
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
        let toc = if self.view == View::Book { self.reader.read(cx).toc().to_vec() } else { Vec::new() };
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
            Action::Desk => self.show_desk(window, cx),
            Action::Notes => self.go_study(Subject::Notes, None, window, cx),
            Action::Search(text) => self.go_study(Subject::Search, Some(text), window, cx),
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
        if self.locked.is_some() && key == "escape" {
            self.leave_locked(window, cx);
            return cx.stop_propagation();
        }
        let is_typing = (self.finder.is_some() || self.locked.is_some()) && key != "k";
        match key {
            _ if is_typing => return,
            "k" if event.keystroke.modifiers.control && self.locked.is_none() => self.find(window, cx),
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
        let view = match self.view {
            View::Book => self.reader.clone().into_any_element(),
            View::Desk => self.home.clone().into_any_element(),
            View::Study => self.study.clone().into_any_element(),
        };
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
            .children(self.locked.as_ref().map(|locked| {
                let name = locked.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                let says = if locked.wrong { "That password did not open it. Try again." } else { "Recto keeps the password in your library, so it is asked for only once." };
                div().id("locked").absolute().inset_0().flex().justify_center().occlude().bg(color(colors.paper).opacity(0.7))
                    .on_click(cx.listener(|this, _, window, cx| this.leave_locked(window, cx)))
                    .child(
                        div().id("locked-card").mt(px(140.0)).h_auto().self_start().w(px(420.0)).max_w(relative(0.92)).p(px(24.0)).rounded(px(12.0))
                            .bg(color(colors.surface)).border_1().border_color(color(colors.line)).shadow_lg()
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .child(div().font_family(FAMILIES[0].1).text_size(px(20.0)).truncate().child(name))
                            .child(div().mt(px(6.0)).mb(px(18.0)).text_size(px(13.0)).text_color(color(if locked.wrong { colors.accent } else { colors.muted })).child(says))
                            .child(div().pb(px(6.0)).border_b_1().border_color(color(colors.line)).text_size(px(17.0)).child(locked.field.clone())),
                    )
            }))
            .children(self.finder.clone())
    }
}

/// Asks for a book before the window is there, so that both are ready together.
pub fn ask_early(asks: &Sender<Ask>, path: PathBuf) {
    _ = asks.send(Ask::Open(path, None));
}
