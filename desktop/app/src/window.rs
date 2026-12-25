//! The window: the desk or the book, one at a time, and what lies over both.

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use gpui::{Role, FocusHandle, Context, Entity, ExternalPaths, KeyDownEvent, MouseMoveEvent, PathPromptOptions, Render, Subscription, Task, Window, WindowBackgroundAppearance, canvas, div, prelude::*, px, relative};

use crate::field::{Field, Typed};
use crate::finder::{Action, Finder};
use crate::home::{Home, Wish};
use crate::librarian::{Errand, News};
use crate::bloom::{Bloom, during};
use crate::motion::{Glide, LONG, MEDIUM, SHORT, arrive};
use crate::awake::Awake;
use crate::bar;
use crate::keys::{Command, Group};
use crate::migration::App;
use crate::page;
use crate::preferences::{Choice, Preferences, Tab};
use crate::reader::{Changed, Dock, EDGE, FRAME, Half, Leave, Panel, PickFonts, Reader, Share, Tell, Room, SECOND, ShowSettings};
use crate::reading::{Leaf, Reading};
use crate::scholar::{Question, Reply};
use crate::fonts;
use crate::facts::Facts;
use crate::review::{Back, Review};
use crate::quote::{Card, Quote, QuoteCard};
use crate::settings::{FAMILIES, fonts_folder};
use crate::shortcuts::{Done, Shortcuts};
use crate::study::{self, Study, Subject, Turn};
use crate::press::{self, Button};
use crate::rail::Spot;
use crate::theme::{self, Light, color, palette};
use crate::tiles::Drawing;
use crate::worker::{self, Answer, Ask, Place};

/// Folders are looked through again when the window is come back to.
const STALE: Duration = Duration::from_secs(30);
/// Narrower than this, the rail would take too much of the page.
const ROOMY: f32 = 960.0;
/// Two books need this much.
const PAIR: f32 = 860.0;
/// Longer over one page, and nobody seems to be there.
const LONG_PAGE: Duration = Duration::from_secs(15 * 60);
/// With a sync folder, while Recto is open.
const SYNCED_EVERY: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq)]
enum View {
    Desk,
    Book,
    Study,
    Reading,
    Shortcuts,
    Settings,
}

impl View {
    /// One only looks at these, and goes on with what was there.
    fn is_aside(self) -> bool {
        matches!(self, View::Shortcuts | View::Settings)
    }
}

/// What a file or folder is picked for.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pick {
    File,
    Folder,
    Sync,
    Restore,
    Fonts,
    /// What another app left: a folder or a backup.
    Other(App),
}

/// The book next to the one that is being read, with a thread of its own.
struct Beside {
    reader: Entity<Reader>,
    /// How far it has come into view.
    joins: Glide,
    _known: [Subscription; 7],
    _hears: Task<()>,
}

/// A book that waits for its password.
struct Locked {
    path: PathBuf,
    wrong: bool,
    field: Entity<Field>,
    is_beside: bool,
}

pub struct Recto {
    locked: Option<Locked>,
    card: Option<(Entity<QuoteCard>, Subscription)>,
    review: Option<(Entity<Review>, Subscription)>,
    pub reader: Entity<Reader>,
    beside: Option<Beside>,
    /// The keys go to the book beside.
    on_side: bool,
    library: PathBuf,
    pub home: Entity<Home>,
    study: Entity<Study>,
    reading: Entity<Reading>,
    /// The window has a bar and round corners of its own.
    is_round: bool,
    shortcuts: Entity<Shortcuts>,
    /// Where the page with the shortcuts leads back to.
    before_shortcuts: View,
    preferences: Entity<Preferences>,
    before_settings: View,
    /// The sidebar over the page, outside a book.
    float: Panel,
    /// The book in view was read elsewhere, so it is read anew once left.
    is_stale: bool,
    /// Where another device is in the book in view, and how far that is.
    elsewhere: Option<(Place, f32)>,
    finder: Option<Entity<Finder>>,
    errands: Sender<Errand>,
    questions: Sender<Question>,
    view: View,
    /// Where Escape in the book leads.
    came_from: View,
    /// Show the next book that opens, rather than just have it ready.
    enters: bool,
    coming: Glide,
    /// The page that was there before, while the new one comes.
    leaving: Option<View>,
    bloom: Option<Bloom>,
    /// The look before the last change of it, and how far that is.
    shown: Option<theme::Palette>,
    before: Option<theme::Palette>,
    seen_colors: Option<theme::Palette>,
    turned: Glide,
    finder_seen: Glide,
    finder_gone: Option<Entity<Finder>>,
    message: Option<String>,
    looked: Instant,
    rail: gpui::ScrollHandle,
    /// The light in the room: which one, and how far it has come.
    light: Option<Light>,
    dawn: Glide,
    /// How far the rail is out, and the page it was last drawn beside.
    side: Glide,
    railed: Option<View>,
    /// The rail comes with the page, rather than being there already.
    arrives: bool,
    awake: Awake,
    /// The last sign of someone being there.
    touched_at: Instant,
}

impl Recto {
    pub fn new(reader: Entity<Reader>, library: PathBuf, errands: Sender<Errand>, questions: Sender<Question>, enters: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let home = cx.new(|cx| Home::new(reader.clone(), errands.clone(), cx));
        cx.subscribe_in(&reader, window, |this, _, _: &Leave, window, cx| this.leave_book(window, cx)).detach();
        cx.subscribe_in(&home, window, |this, _, wish: &Wish, window, cx| match wish {
            Wish::Open(book) => this.open_known(book.id, book.uri.clone().into(), window, cx),
            Wish::Beside(book) => this.open_beside(book.id, book.uri.clone().into(), window, cx),
            Wish::GoOn => this.go_on(window, cx),
            Wish::Study(subject) => this.go_study(*subject, None, window, cx),
            Wish::Shortcuts => this.go_shortcuts(window, cx),
            Wish::Settings(tab) => {
                this.preferences.update(cx, |preferences, cx| preferences.show(*tab, cx));
                if this.view != View::Settings {
                    this.go_settings(window, cx);
                }
            }
            Wish::Dock => this.dock(true, window, cx),
            Wish::Reading => this.go_reading(window, cx),
            Wish::Desk => {
                if this.view != View::Desk {
                    this.show_desk(window, cx);
                }
            }
            Wish::Find => this.find(window, cx),
            Wish::PickFile => this.pick(Pick::File, cx),
            Wish::PickFolder => this.pick(Pick::Folder, cx),
            Wish::SyncFolder => this.pick(Pick::Sync, cx),
            Wish::Backup => this.back_up(cx),
            Wish::Restore => this.pick(Pick::Restore, cx),
            Wish::Bring(app) => this.pick(Pick::Other(*app), cx),
        })
        .detach();
        let study = cx.new(|cx| Study::new(reader.clone(), home.clone(), errands.clone(), questions.clone(), cx));
        cx.subscribe_in(&study, window, |this, _, turn: &Turn, window, cx| match turn {
            Turn::Open { book, place, text } => this.open_place(*book, *place, text, window, cx),
            Turn::Export(text) => this.export(text.clone(), cx),
            Turn::Share(quote) => this.show_card(quote.clone(), window, cx),
            Turn::Leave => this.show_desk(window, cx),
        })
        .detach();
        let reading = cx.new(|cx| Reading::new(reader.clone(), home.clone(), errands.clone(), cx));
        cx.subscribe_in(&reading, window, |this, _, leaf: &Leaf, window, cx| match leaf {
            Leaf::Open(id) => {
                let known = this.home.read(cx).library.books.iter().find(|book| book.id == *id).map(|book| book.uri.clone());
                if let Some(uri) = known {
                    this.open_known(*id, uri.into(), window, cx);
                }
            }
            Leaf::Leave => this.show_desk(window, cx),
        })
        .detach();
        let shortcuts = cx.new(|cx| Shortcuts::new(reader.clone(), cx));
        cx.subscribe_in(&shortcuts, window, |this, _, _: &Done, window, cx| this.leave_shortcuts(window, cx)).detach();
        let preferences = cx.new(|cx| Preferences::new(reader.clone(), home.clone(), cx));
        cx.subscribe_in(&preferences, window, |this, _, choice: &Choice, window, cx| match choice {
            Choice::Keys => this.go_shortcuts(window, cx),
            Choice::Leave => this.go_settings(window, cx),
        })
        .detach();
        cx.subscribe_in(&reader, window, |this, _, _: &ShowSettings, window, cx| this.look_settings(window, cx)).detach();
        cx.subscribe_in(&reader, window, |this, _, _: &Dock, window, cx| this.dock(true, window, cx)).detach();
        cx.subscribe(&reader, |this, _, _: &PickFonts, cx| this.pick(Pick::Fonts, cx)).detach();
        cx.subscribe(&reader, |this, _, tell: &Tell, cx| this.tell(tell, cx)).detach();
        cx.subscribe_in(&reader, window, |this, _, share: &Share, window, cx| this.show_card(share.0.clone(), window, cx)).detach();
        cx.subscribe(&reader, |this, first, _: &Changed, cx| {
            let settings = first.read(cx).settings.clone();
            if let Some(beside) = &this.beside {
                beside.reader.update(cx, |reader, cx| reader.adopt(&settings, cx));
            }
        })
        .detach();
        cx.observe_window_activation(window, |this, window, cx| {
            let is_active = window.is_window_active();
            this.attend(window, cx);
            // What another device wrote is read, and what was read here written.
            _ = this.errands.send(Errand::Sync);
            if is_active && this.looked.elapsed() > STALE {
                this.look();
            }
        })
        .detach();
        // A button went away with its panel.
        cx.on_focus_lost(window, |this, window, cx| {
            let ground = this.ground(cx);
            window.focus(&ground, cx);
        })
        .detach();
        // The window may stay in front long after reading went on elsewhere.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(SYNCED_EVERY).await;
                let asked = this.update(cx, |this: &mut Self, cx| {
                    this.stay_awake(cx);
                    if this.home.read(cx).synced.folder.is_some() {
                        _ = this.errands.send(Errand::Sync);
                    }
                });
                if asked.is_err() {
                    break;
                }
            }
        })
        .detach();
        let mut this =
            Self {
            reader,
            beside: None,
            on_side: false,
            library,
            home,
            study,
            reading,
            is_round: false,
            shortcuts,
            before_shortcuts: View::Desk,
            preferences,
            before_settings: View::Desk,
            float: Panel { glide: Glide::still(0.0), by_edge: false },
            is_stale: false,
            elsewhere: None,
            finder: None,
            locked: None,
            card: None,
            review: None,
            errands,
            questions,
            view: if enters { View::Book } else { View::Desk },
            came_from: View::Desk,
            enters,
            coming: Glide::still(1.0), leaving: None, bloom: None, shown: None, before: None, seen_colors: None, turned: Glide::still(1.0), finder_seen: Glide::still(0.0), finder_gone: None, message: None, looked: Instant::now(), rail: gpui::ScrollHandle::new(), light: None, dawn: Glide::still(1.0), side: Glide::still(0.0), railed: None, arrives: false, awake: Awake::new(cx), touched_at: Instant::now() };
        this.look();
        this.focus(window, cx);
        if enters {
            this.reader.update(cx, |reader, _| reader.enter());
        }
        this
    }

    /// The screen stays on while a book is read, but not all night over a page
    /// that nobody turns.
    fn stay_awake(&mut self, cx: &gpui::App) {
        let reader = self.active().read(cx);
        let is_there = reader.is_attended() && (reader.moves_itself() || self.touched_at.elapsed() < LONG_PAGE);
        let on = self.view == View::Book && is_there && (reader.settings.awake || reader.moves_itself());
        self.awake.set(on);
    }

    fn look(&mut self) {
        self.looked = Instant::now();
        _ = self.errands.send(Errand::Scan);
    }

    /// What has the keys when no field and no button does.
    fn ground(&self, cx: &gpui::App) -> FocusHandle {
        match self.view {
            View::Book => self.active().read(cx).focus.clone(),
            View::Desk => self.home.read(cx).focus.clone(),
            View::Reading => self.reading.read(cx).focus.clone(),
            View::Shortcuts => self.shortcuts.read(cx).focus.clone(),
            View::Settings => self.preferences.read(cx).focus.clone(),
            View::Study => self.study.read(cx).focus.clone(),
        }
    }

    fn is_typing(&self, window: &Window, cx: &gpui::App) -> bool {
        self.finder.is_some() || self.locked.is_some() || self.card.is_some() || self.review.is_some() || match self.view {
            View::Book => self.active().read(cx).is_typing(window, cx),
            View::Desk => self.home.read(cx).is_typing(window, cx),
            View::Study => self.study.read(cx).is_typing(window, cx),
            View::Reading | View::Shortcuts | View::Settings => false,
        }
    }

    /// Goes to the next button with Tab, unless Tab was given to a command.
    /// Any other key than those that press a button leaves it again.
    fn move_on(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.finder.is_some() || self.locked.is_some() {
            return false;
        }
        let (stroke, ground) = (&event.keystroke, self.ground(cx));
        let keys = &self.reader.read(cx).settings.keys;
        let groups: &[Group] = match self.view {
            View::Book => &[Group::Selection, Group::Book],
            View::Desk => &[Group::Desk],
            _ => &[Group::Pages],
        };
        let is_free = groups.iter().chain(&[Group::Everywhere]).all(|&group| keys.command(group, stroke).is_none());
        let is_bare = !(stroke.modifiers.control || stroke.modifiers.alt || stroke.modifiers.platform);
        if stroke.key == "tab" && is_bare && is_free && !self.active().read(cx).is_writing() {
            // From the page itself it goes to the first of all, which is in the panel if one is open.
            if ground.is_focused(window) {
                window.blur(cx);
            }
            press::follow();
            if stroke.modifiers.shift { window.focus_prev(cx) } else { window.focus_next(cx) }
            if window.focused(cx).is_none() {
                window.focus(&ground, cx);
            }
            cx.notify();
            return true;
        }
        if !matches!(stroke.key.as_str(), "tab" | "enter" | "space") && !self.is_typing(window, cx) && !ground.is_focused(window) {
            window.focus(&ground, cx);
        }
        false
    }

    fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.view == View::Study {
            return self.study.update(cx, |study, cx| study.focus(window, cx));
        }
        window.focus(&self.ground(cx), cx);
    }

    fn turn_to(&mut self, view: View, window: &mut Window, cx: &mut Context<Self>) {
        if self.view != view {
            if view == View::Book {
                // A look at the settings changes nothing about that.
                if !self.view.is_aside() {
                    self.came_from = self.view;
                }
                self.reader.update(cx, |reader, _| reader.enter());
                if let Some(beside) = &self.beside {
                    beside.reader.update(cx, |reader, _| reader.enter());
                }
                self.attend(window, cx);
            } else if self.view == View::Book {
                if !view.is_aside() {
                    self.close_beside(window, cx);
                } else if let Some(beside) = &self.beside {
                    beside.reader.update(cx, |reader, cx| reader.settle(cx));
                }
                self.reader.update(cx, |reader, cx| reader.settle(cx));
                self.elsewhere = None;
                _ = self.errands.send(Errand::Sync);
                if std::mem::take(&mut self.is_stale) {
                    self.make_ready(cx);
                }
            }
            self.bloom = self.bloom_for(view, cx);
            // A book lets go of its page at once, so only the others stay in sight.
            self.leaving = (self.view != View::Book).then_some(self.view);
            press::rest();
            self.view = view;
            if !self.float.by_edge || view == View::Book {
                self.float.glide = Glide::still(0.0);
            }
            self.coming = Glide::still(0.0);
            self.coming.glide(1.0, if self.bloom.is_some() { LONG } else { MEDIUM }, !cx.reduce_motion());
        }
        self.focus(window, cx);
        cx.notify();
    }

    /// Between the desk and a book the cover becomes the page, or the page the cover.
    fn bloom_for(&self, view: View, cx: &Context<Self>) -> Option<Bloom> {
        let opens = match (self.view, view) {
            (View::Desk, View::Book) => true,
            (View::Book, View::Desk) => false,
            _ => return None,
        };
        let (book, _) = self.reader.read(cx).reading().filter(|_| !cx.reduce_motion() && self.beside.is_none())?;
        let home = self.home.read(cx);
        let from = home.spots.borrow().get(&book).copied();
        // Opened from a menu, with its cover out of sight.
        if opens && from.is_none() {
            return None;
        }
        if !opens {
            home.spots.borrow_mut().clear();
        }
        Some(Bloom { book, picture: home.picture(book), spots: home.spots.clone(), from: from.filter(|_| opens) })
    }

    /// A page that is not a book.
    fn plain_view(&self, view: View) -> gpui::AnyElement {
        match view {
            View::Desk => self.home.clone().into_any_element(),
            View::Study => self.study.clone().into_any_element(),
            View::Reading => self.reading.clone().into_any_element(),
            View::Shortcuts => self.shortcuts.clone().into_any_element(),
            View::Settings => self.preferences.clone().into_any_element(),
            View::Book => div().into_any_element(),
        }
    }

    fn leave_book(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // One at a time.
        if self.beside.is_some() {
            return self.close_beside(window, cx);
        }
        if self.came_from == View::Reading {
            return self.go_reading(window, cx);
        }
        // Back to the notes or places found, if that is where it began.
        if self.came_from == View::Study {
            let subject = self.study.read(cx).subject;
            if subject == Subject::Notes {
                return self.go_study(subject, None, window, cx);
            }
            window.set_window_title(crate::settings::NAME);
            return self.turn_to(View::Study, window, cx);
        }
        self.show_desk(window, cx);
    }

    pub fn show_desk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.set_window_title(crate::settings::NAME);
        self.home.update(cx, Home::come);
        self.turn_to(View::Desk, window, cx);
    }

    /// Shows the shortcuts, or goes back if they are there.
    fn go_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.view == View::Shortcuts {
            return self.leave_shortcuts(window, cx);
        }
        self.before_shortcuts = self.view;
        self.shortcuts.update(cx, Shortcuts::come);
        self.turn_to(View::Shortcuts, window, cx);
    }

    fn leave_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.turn_to(self.before_shortcuts, window, cx);
    }

    /// Shows the settings, or goes back if they are there.
    fn go_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.view == View::Settings {
            return self.turn_to(self.before_settings, window, cx);
        }
        // The two lead to each other, and both back to where it began.
        match self.view {
            View::Shortcuts if self.before_shortcuts != View::Settings => self.before_settings = self.before_shortcuts,
            View::Shortcuts => {}
            view => self.before_settings = view,
        }
        self.turn_to(View::Settings, window, cx);
    }

    fn look_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.preferences.update(cx, |preferences, cx| preferences.show(Tab::Look, cx));
        self.go_settings(window, cx);
    }

    /// The sidebar as it lies over the page: whether it is open, and by the edge.
    fn floats(&self, cx: &mut Context<Self>) -> (bool, bool) {
        if self.view == View::Book {
            let reader = self.active().clone();
            return reader.update(cx, |reader, _| (reader.floats().is_open(), reader.floats().by_edge));
        }
        (self.float.is_open(), self.float.by_edge)
    }

    fn slide(&mut self, open: bool, by_edge: bool, cx: &mut Context<Self>) {
        if self.view == View::Book {
            self.active().clone().update(cx, |reader, cx| reader.slide(open, by_edge, cx));
        } else if self.float.is_open() != open {
            self.float.by_edge = by_edge;
            self.float.glide.glide(if open { 1.0 } else { 0.0 }, LONG, !cx.reduce_motion());
        }
        cx.notify();
    }

    /// Puts the sidebar over the page there, or takes it away, at once.
    fn hold(&mut self, at: f32, cx: &mut Context<Self>) {
        let panel = |panel: &mut Panel| (panel.glide, panel.by_edge) = (Glide::still(at), true);
        if self.view == View::Book { self.active().clone().update(cx, |reader, _| panel(reader.floats())) } else { panel(&mut self.float) }
    }

    /// The sidebar stays beside the page from now on, or no longer.
    fn dock(&mut self, by_button: bool, window: &mut Window, cx: &mut Context<Self>) {
        if f32::from(window.viewport_size().width) < ROOMY {
            // There is only room for it over the page.
            let (is_open, _) = self.floats(cx);
            return self.slide(!is_open, false, cx);
        }
        let in_book = self.view == View::Book;
        let settings = &self.reader.read(cx).settings;
        let docks = !(if in_book { settings.rail_in_book } else { settings.rail });
        self.reader.update(cx, |reader, cx| reader.change(cx, |own| if in_book { own.rail_in_book = docks } else { own.rail = docks }));
        if !docks {
            // The pointer is still on it, so it only leaves with that.
            self.hold(if by_button { 1.0 } else { 0.0 }, cx);
        }
        cx.notify();
    }

    /// The left edge brings in the sidebar, the same that can stay beside the page.
    fn moved(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.touched_at = Instant::now();
        if event.pressed_button.is_some() || self.finder.is_some() || self.locked.is_some() || self.home.read(cx).library.books.is_empty() {
            return;
        }
        let (x, (is_open, by_edge)) = (f32::from(event.position.x), self.floats(cx));
        if x < EDGE && !is_open && bar::out() == 0.0 {
            self.slide(true, true, cx);
        } else if is_open && by_edge && x > bar::RAIL + 60.0 && !self.is_typing(window, cx) {
            self.slide(false, false, cx);
        }
    }

    fn go_reading(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.set_window_title(crate::settings::NAME);
        self.turn_to(View::Reading, window, cx);
        self.reading.update(cx, Reading::come);
    }

    /// Has the book ready that was read last on any device.
    fn make_ready(&mut self, cx: &mut Context<Self>) {
        let books = &self.home.read(cx).library.books;
        let last = books.iter().filter(|book| book.opened_at > 0 && !book.finished).max_by_key(|book| book.opened_at);
        let last = last.map(|book| PathBuf::from(&book.uri)).filter(|path| path.is_file());
        if let Some(path) = last.or_else(|| self.reader.read(cx).path().cloned()) {
            self.reader.update(cx, |reader, cx| reader.make_ready(path, cx));
        }
    }

    /// Something came from another device or a backup.
    fn arrived(&mut self, cx: &mut Context<Self>) {
        if self.view == View::Book {
            // The page does not jump while it is read.
            self.is_stale = true;
            self.reader.read(cx).marks_changed();
            self.reader.read(cx).ask_elsewhere();
        } else if !self.enters {
            self.make_ready(cx);
        }
    }

    fn back_up(&mut self, cx: &mut Context<Self>) {
        let name = format!("Recto backup {}.json", crate::dates::today());
        let chosen = cx.prompt_for_new_path(&documents(), Some(&name));
        cx.spawn(async move |this, cx| {
            let answer = chosen.await;
            _ = this.update(cx, |this, cx| {
                match answer {
                    Ok(Ok(Some(path))) => {
                        let settings = this.reader.read(cx).settings.export();
                        _ = this.errands.send(Errand::Backup(path, settings));
                    }
                    Ok(Err(error)) => this.message = Some(format!("The file chooser did not open: {error}")),
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    #[cfg(feature = "drive")]
    pub fn bring(&self, path: PathBuf) {
        _ = self.errands.send(Errand::Bring(App::KoReader, path));
    }

    /// What a script cannot do in the file chooser.
    #[cfg(feature = "drive")]
    pub fn with_file(&self, path: PathBuf, restores: bool, cx: &gpui::App) {
        let settings = self.reader.read(cx).settings.export();
        _ = self.errands.send(if restores { Errand::Restore(path) } else { Errand::Backup(path, settings) });
    }

    /// Saves everything before the app ends.
    pub fn finish(&mut self, cx: &mut gpui::App) {
        self.reader.update(cx, |reader, cx| reader.finish(cx));
        if let Some(beside) = &self.beside {
            beside.reader.update(cx, |reader, cx| reader.finish(cx));
        }
        let (done, wait) = std::sync::mpsc::channel();
        if self.errands.send(Errand::Finish(done)).is_ok() {
            _ = wait.recv_timeout(Duration::from_secs(2));
        }
    }

    fn go_study(&mut self, subject: Subject, text: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        window.set_window_title(crate::settings::NAME);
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

    fn tell(&mut self, tell: &Tell, cx: &mut Context<Self>) {
        self.message = Some(tell.0.clone());
        cx.notify();
    }

    /// A passage as a picture, over everything else.
    fn show_card(&mut self, quote: Quote, window: &mut Window, cx: &mut Context<Self>) {
        let colors = theme::settled(&self.reader.read(cx).settings.theme, window.appearance());
        let card = cx.new(|cx| QuoteCard::new(quote, colors, cx));
        let focus = card.read(cx).focus.clone();
        window.focus(&focus, cx);
        let hears = cx.subscribe_in(&card, window, |this, _, said: &Card, window, cx| match said {
            Card::Close => this.close_card(window, cx),
            Card::Save(picture, name) => this.save_picture(picture.clone(), name, cx),
        });
        self.card = Some((card, hears));
        cx.notify();
    }

    /// A month or a year, told like a story over the whole window.
    fn look_back(&mut self, facts: Box<Facts>, window: &mut Window, cx: &mut Context<Self>) {
        if facts.is_empty() || self.view != View::Reading {
            return;
        }
        let colors = theme::settled(&self.reader.read(cx).settings.theme, window.appearance());
        let home = self.home.clone();
        let review = cx.new(|cx| Review::new(facts, home, colors, cx));
        let focus = review.read(cx).focus.clone();
        window.focus(&focus, cx);
        let hears = cx.subscribe_in(&review, window, |this, review, said: &Back, window, cx| match said {
            Back::Close => {
                review.update(cx, |review, _| review.leave(window));
                this.review = None;
                this.focus(window, cx);
                cx.notify();
            }
            Back::Save(picture, name) => this.save_picture(picture.clone(), name, cx),
        });
        self.review = Some((review, hears));
        cx.notify();
    }

    fn close_card(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.card = None;
        self.focus(window, cx);
        cx.notify();
    }

    /// Asks where to, and tells how it went.
    fn save_picture(&mut self, picture: std::sync::Arc<image::RgbaImage>, name: &str, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_new_path(&pictures(), Some(name));
        cx.spawn(async move |this, cx| {
            let said = match chosen.await {
                Ok(Ok(Some(path))) => {
                    let path = if path.extension().is_none() { path.with_extension("png") } else { path };
                    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    let saved = cx.background_executor().spawn(async move { std::fs::write(path, crate::picture::png(&picture).unwrap_or_default()) }).await;
                    Some(saved.map_or_else(|error| format!("The picture could not be saved: {error}"), |()| format!("Saved as “{name}”.")))
                }
                Ok(Err(error)) => Some(format!("The file chooser did not open: {error}")),
                _ => None,
            };
            _ = this.update(cx, |this, cx| {
                this.message = said.or(this.message.take());
                cx.notify();
            });
        })
        .detach();
    }

    fn export(&mut self, text: String, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_new_path(&documents(), Some("Recto notes.md"));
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

    /// Opens a book next to the one that is being read.
    fn open_beside(&mut self, id: i64, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some((open, _)) = self.reader.read(cx).reading() else { return self.open(path, cx) };
        if open == id {
            self.message = Some("That is the book you are reading.".into());
            return cx.notify();
        }
        (self.message, self.locked) = (None, None);
        if self.view != View::Book {
            self.reader.read(cx).name_window(window);
            self.turn_to(View::Book, window, cx);
        }
        if self.beside.is_none() {
            let drawing = Drawing::default();
            let (asks, answers) = worker::start(self.library.clone(), &crate::FONTS, self.errands.clone(), drawing.clone());
            let reader = self.reader.update(cx, |first, cx| cx.new(|cx| first.second(asks, drawing, cx)));
            let known = [
                cx.subscribe_in(&reader, window, |this, _, _: &Leave, window, cx| this.close_beside(window, cx)),
                cx.subscribe_in(&reader, window, |this, _, _: &ShowSettings, window, cx| this.look_settings(window, cx)),
                cx.subscribe_in(&reader, window, |this, _, _: &Dock, window, cx| this.dock(true, window, cx)),
                cx.subscribe(&reader, |this, second, _: &Changed, cx| {
                    let settings = second.read(cx).settings.clone();
                    this.reader.update(cx, |reader, cx| reader.adopt(&settings, cx));
                }),
                cx.subscribe(&reader, |this, _, tell: &Tell, cx| this.tell(tell, cx)),
                cx.subscribe(&reader, |this, _, _: &PickFonts, cx| this.pick(Pick::Fonts, cx)),
                cx.subscribe_in(&reader, window, |this, _, share: &Share, window, cx| this.show_card(share.0.clone(), window, cx)),
            ];
            let hears = cx.spawn_in(window, async move |this, cx| {
                while let Ok(answer) = answers.recv().await {
                    if this.update_in(cx, |this, window, cx| this.hear_beside(answer, window, cx)).is_err() {
                        break;
                    }
                }
            });
            let mut joins = Glide::still(0.0);
            joins.glide(1.0, LONG, !cx.reduce_motion());
            self.beside = Some(Beside { reader, joins, _known: known, _hears: hears });
        }
        if let Some(beside) = &self.beside {
            beside.reader.update(cx, |reader, cx| reader.open(path, cx));
        }
        self.go_side(true, window, cx);
    }

    fn hear_beside(&mut self, answer: Answer, window: &mut Window, cx: &mut Context<Self>) {
        let Some(reader) = self.beside.as_ref().map(|beside| beside.reader.clone()) else { return };
        match answer {
            Answer::Failed(message) => {
                self.message = Some(message);
                if reader.read(cx).reading().is_none() {
                    self.close_beside(window, cx);
                }
            }
            Answer::Locked { path, wrong } => self.ask_password(path, wrong, true, window, cx),
            // Only the first book is asked about these.
            Answer::Elsewhere(..) | Answer::Passage(_) => {}
            answer => {
                let opened = matches!(answer, Answer::Opened(_));
                reader.update(cx, |reader, cx| reader.hear(answer, window, cx));
                if opened {
                    self.locked = None;
                    if self.view == View::Book {
                        reader.update(cx, |reader, _| reader.enter());
                        self.go_side(self.on_side, window, cx);
                    }
                    _ = self.errands.send(Errand::Refresh);
                }
            }
        }
        cx.notify();
    }

    fn close_beside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(beside) = self.beside.take() else { return };
        beside.reader.update(cx, |reader, cx| reader.finish(cx));
        if self.locked.as_ref().is_some_and(|locked| locked.is_beside) {
            self.locked = None;
        }
        _ = self.errands.send(Errand::Refresh);
        _ = self.errands.send(Errand::Sync);
        self.go_side(false, window, cx);
    }

    /// Goes to one of the two books. Only the time with that one is counted.
    fn go_side(&mut self, on_side: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.on_side = on_side && self.beside.is_some();
        self.active().read(cx).name_window(window);
        self.attend(window, cx);
        self.focus(window, cx);
        cx.notify();
    }

    fn attend(&self, window: &Window, cx: &mut Context<Self>) {
        let (is_active, on_side) = (window.is_window_active(), self.on_side);
        self.reader.update(cx, |reader, _| {
            reader.is_active = !on_side;
            reader.attend(is_active && !on_side);
        });
        if let Some(beside) = &self.beside {
            beside.reader.update(cx, |reader, _| {
                reader.is_active = on_side;
                reader.attend(is_active && on_side);
            });
        }
    }

    /// The book that has the keys.
    fn active(&self) -> &Entity<Reader> {
        match &self.beside {
            Some(beside) if self.on_side => &beside.reader,
            _ => &self.reader,
        }
    }

    /// Asks which book to put beside this one.
    fn find_beside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let colors = palette(&self.reader.read(cx).settings.theme, window.appearance());
        let open = self.reader.read(cx).reading().map(|(id, _)| id);
        let books = self.home.read(cx).library.books.iter().filter(|book| Some(book.id) != open).cloned().collect();
        let finder = cx.new(|cx| Finder::beside(books, colors, cx));
        self.show_finder(finder, window, cx);
    }

    fn open_known(&mut self, id: i64, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let is_in = |reader: &Entity<Reader>, cx: &Context<Self>| reader.read(cx).reading().is_some_and(|(open, _)| open == id);
        if self.beside.as_ref().is_some_and(|beside| is_in(&beside.reader, cx)) {
            self.go_side(true, window, cx);
        } else if is_in(&self.reader, cx) {
            self.reader.read(cx).name_window(window);
            self.turn_to(View::Book, window, cx);
            self.go_side(false, window, cx);
        } else {
            self.open(path, cx);
        }
    }

    pub fn open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.message = None;
        self.locked = None;
        if path.is_dir() {
            _ = self.errands.send(Errand::AddFolder(path));
        } else if let Some(beside) = self.beside.as_ref().filter(|_| self.on_side) {
            beside.reader.update(cx, |reader, cx| reader.open(path, cx));
        } else {
            self.enters = true;
            self.reader.update(cx, |reader, cx| reader.open(path, cx));
        }
        cx.notify();
    }

    fn pick(&mut self, what: Pick, cx: &mut Context<Self>) {
        let folder = matches!(what, Pick::Folder | Pick::Sync | Pick::Other(App::KoReader));
        let prompt = Some(match what { Pick::File => "Open", Pick::Folder => "Add", Pick::Sync => "Sync here", Pick::Restore => "Restore", Pick::Fonts => "Add", Pick::Other(_) => "Bring over" }.into());
        let chosen = cx.prompt_for_paths(PathPromptOptions { files: !folder, directories: folder, multiple: what == Pick::Fonts, prompt });
        cx.spawn(async move |this, cx| {
            let answer = chosen.await;
            _ = this.update(cx, |this, cx| {
                match answer {
                    Ok(Ok(Some(paths))) if what == Pick::Fonts => this.add_fonts(&paths, cx),
                    Ok(Ok(Some(paths))) => paths.into_iter().next().into_iter().for_each(|path| match what {
                        Pick::Sync => _ = this.errands.send(Errand::SyncFolder(Some(path))),
                        Pick::Restore => _ = this.errands.send(Errand::Restore(path)),
                        Pick::Other(app) => _ = this.errands.send(Errand::Bring(app, path)),
                        Pick::File | Pick::Folder | Pick::Fonts => this.open(path, cx),
                    }),
                    Ok(Err(error)) => this.message = Some(format!("The file chooser did not open: {error}")),
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Keeps fonts the reader chose, and sets books in the last of them.
    pub fn add_fonts(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let (family, files, problem) = fonts::add(&fonts_folder(), paths);
        _ = cx.text_system().add_fonts(files.iter().map(|file| (*file).into()).collect());
        for reader in [Some(&self.reader), self.beside.as_ref().map(|beside| &beside.reader)].into_iter().flatten() {
            reader.read(cx).learn_fonts(&files);
        }
        if let Some(index) = family.and_then(fonts::own) {
            self.reader.update(cx, |reader, cx| reader.change_all(cx, |settings| settings.family = index));
        }
        self.message = problem;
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
                    self.ask_password(path, wrong, false, window, cx);
                }
            }
            Answer::Elsewhere(place, progress) => {
                let is_here = self.reader.read(cx).reading().is_some_and(|(_, here)| here == place);
                self.elsewhere = (self.view == View::Book && !is_here).then_some((place, progress));
            }
            Answer::Passage(page) => self.home.update(cx, |home, cx| home.passage_came(page, cx)),
            answer => {
                let opened = matches!(answer, Answer::Opened(_));
                self.reader.update(cx, |reader, cx| reader.hear(answer, window, cx));
                if opened {
                    self.locked = None;
                    self.elsewhere = None;
                    // Another book may come while one is in view.
                    if self.view == View::Book {
                        self.reader.update(cx, |reader, _| reader.enter());
                    }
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

    fn ask_password(&mut self, path: PathBuf, wrong: bool, is_beside: bool, window: &mut Window, cx: &mut Context<Self>) {
        let colors = palette(&self.reader.read(cx).settings.theme, window.appearance());
        let field = cx.new(|cx| Field::new("Password", colors, cx).secret());
        window.focus(&field.read(cx).focus.clone(), cx);
        cx.subscribe(&field, |this, field, typed: &Typed, cx| {
            let text = field.read(cx).text.clone();
            if matches!(typed, Typed::Done) && !text.is_empty()
                && let Some(locked) = &this.locked
            {
                let reader = this.beside.as_ref().filter(|_| locked.is_beside).map_or(&this.reader, |beside| &beside.reader);
                reader.read(cx).unlock(locked.path.clone(), Some(text));
            }
        })
        .detach();
        self.locked = Some(Locked { path, wrong, field, is_beside });
    }

    /// Gives up on a locked book.
    fn leave_locked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.locked, self.enters) = (None, false);
        if self.beside.as_ref().is_some_and(|beside| beside.reader.read(cx).reading().is_none()) {
            return self.close_beside(window, cx);
        }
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
            reply => {
                let reader = self.beside.as_ref().filter(|_| reply.number() >= SECOND).map_or(&self.reader, |beside| &beside.reader);
                reader.clone().update(cx, |reader, cx| reader.learned(reply, cx));
            }
        }
    }

    pub fn learn(&mut self, news: News, window: &mut Window, cx: &mut Context<Self>) {
        match news {
            News::Library(library) => {
                self.home.update(cx, |home, cx| home.know(library, cx));
                _ = self.questions.send(Question::CatchUp);
                // A mark made just before may only be saved now.
                match self.view {
                    View::Study => _ = self.errands.send(Errand::Marks),
                    View::Reading => self.reading.read(cx).refresh(),
                    _ => {}
                }
            }
            News::Marks(marked) => {
                // One may have been removed from the book that is open.
                self.reader.read(cx).marks_changed();
                if let Some(beside) = &self.beside {
                    beside.reader.read(cx).marks_changed();
                }
                self.study.update(cx, |study, cx| study.know_marks(marked, cx));
            }
            News::Cover(book, width, cover) => self.home.update(cx, |home, cx| home.cover_came(book, width, cover, window, cx)),
            News::Synced(synced) => self.home.update(cx, |home, cx| {
                home.synced = synced;
                cx.notify();
            }),
            News::Arrived => self.arrived(cx),
            News::Restored(settings, books) => {
                self.reader.update(cx, |reader, cx| reader.change(cx, |own| own.restore(&settings)));
                self.message = Some(if books == 1 { "One book’s places and notes are back.".into() } else { format!("The places and notes of {books} books are back.") });
            }
            News::Facts(facts) => self.look_back(facts, window, cx),
            News::Diary(diary) => self.reading.update(cx, |reading, cx| reading.know(diary, cx)),
            News::Stats(book, stats) => self.home.update(cx, |home, cx| home.stats_came(book, stats, cx)),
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
        let toc = if self.view == View::Book { self.active().read(cx).toc().to_vec() } else { Vec::new() };
        let keys = self.reader.read(cx).settings.keys.clone();
        let finder = cx.new(|cx| Finder::new(books, toc, &keys, self.view == View::Book, colors, cx));
        self.show_finder(finder, window, cx);
    }

    fn show_finder(&mut self, finder: Entity<Finder>, window: &mut Window, cx: &mut Context<Self>) {
        let focus = finder.read(cx).field.read(cx).focus.clone();
        window.focus(&focus, cx);
        cx.subscribe_in(&finder, window, |this, finder, action: &Action, window, cx| {
            // On its way out it does nothing more.
            if this.finder.as_ref() != Some(finder) {
                return;
            }
            this.finder_gone = this.finder.take();
            this.finder_seen.toward(0.0, !cx.reduce_motion());
            this.focus(window, cx);
            this.act(action, window, cx);
            cx.notify();
        })
        .detach();
        self.finder = Some(finder);
        self.finder_gone = None;
        self.finder_seen = Glide::still(0.0);
        self.finder_seen.toward(1.0, !cx.reduce_motion());
    }

    fn act(&mut self, action: &Action, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            Action::Close => {}
            Action::Book(id, uri) => self.open_known(*id, uri.into(), window, cx),
            Action::Beside(id, uri) => self.open_beside(*id, uri.into(), window, cx),
            Action::Chapter(chapter, anchor) => self.active().clone().update(cx, |reader, cx| reader.jump_to_entry(*chapter, anchor.as_deref(), cx)),
            Action::Desk => self.show_desk(window, cx),
            Action::Notes => self.go_study(Subject::Notes, None, window, cx),
            Action::Search(text) => self.go_study(Subject::Search, Some(text), window, cx),
            Action::Shortcuts => self.go_shortcuts(window, cx),
            Action::Settings => self.look_settings(window, cx),
            Action::Reading => self.go_reading(window, cx),
            Action::Sync if self.home.read(cx).synced.folder.is_some() => _ = self.errands.send(Errand::Sync),
            Action::Sync => self.pick(Pick::Sync, cx),
            Action::Backup => self.back_up(cx),
            Action::Restore => self.pick(Pick::Restore, cx),
            Action::PickFile => self.pick(Pick::File, cx),
            Action::PickFolder => self.pick(Pick::Folder, cx),
            Action::Look => self.look(),
            Action::Theme(name) => self.reader.update(cx, |reader, cx| reader.change(cx, |settings| settings.theme = (*name).into())),
            Action::Scroll => self.reader.update(cx, |reader, cx| reader.change(cx, |settings| settings.scroll = !settings.scroll)),
            Action::Run(command) => self.active().clone().update(cx, |reader, cx| reader.run(*command, window, cx)),
            Action::Fullscreen => window.toggle_fullscreen(),
            Action::Quit => window.remove_window(),
        }
    }

    /// A click in the other book goes there.
    fn touched(&mut self, x: f32, window: &mut Window, cx: &mut Context<Self>) {
        if self.view != View::Book && self.float.is_open() && x > bar::RAIL + FRAME {
            self.slide(false, false, cx);
        }
        let on_side = x >= Room::of(Half::Second, window).from;
        if self.view == View::Book && self.is_split(window) && self.finder.is_none() && self.locked.is_none() && on_side != self.on_side {
            self.on_side = on_side;
            self.active().read(cx).name_window(window);
            self.attend(window, cx);
            cx.notify();
        }
    }

    /// Whether there is room for both books. If not, the one with the keys is seen.
    fn is_split(&self, window: &Window) -> bool {
        self.beside.is_some() && f32::from(window.viewport_size().width) >= PAIR
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.touched_at = Instant::now();
        if self.view == View::Book && self.active().clone().update(cx, |reader, cx| reader.wake(cx)) {
            return cx.stop_propagation();
        }
        let key = event.keystroke.key.as_str();
        if self.message.take().is_some() {
            cx.notify();
            if key == "escape" {
                return cx.stop_propagation();
            }
        }
        if let Some((review, _)) = &self.review {
            review.clone().update(cx, |review, cx| review.key(event, cx));
            return cx.stop_propagation();
        }
        if let Some((card, _)) = &self.card {
            card.clone().update(cx, |card, cx| card.key(event, cx));
            return cx.stop_propagation();
        }
        if self.locked.is_some() && key == "escape" {
            self.leave_locked(window, cx);
            return cx.stop_propagation();
        }
        if key == "escape" && self.view != View::Book && self.float.is_open() && self.finder.is_none() {
            self.slide(false, false, cx);
            return cx.stop_propagation();
        }
        if self.view == View::Shortcuts && self.shortcuts.read(cx).is_waiting() {
            // The key is given away, and presses nothing.
            window.prevent_default();
            return;
        }
        if self.move_on(event, window, cx) {
            return cx.stop_propagation();
        }
        let settings = &self.reader.read(cx).settings;
        let in_book = settings.keys.command(Group::Book, &event.keystroke).filter(|command| self.view == View::Book && matches!(command, Command::Beside | Command::Other));
        let Some(command) = in_book.or_else(|| settings.keys.command(Group::Everywhere, &event.keystroke)) else { return };
        // Letters and signs that go into a field are not commands.
        let keys = event.keystroke.modifiers;
        let is_letter = !(keys.control || keys.alt || keys.platform) && (key == "space" || key.chars().count() == 1);
        if is_letter && self.is_typing(window, cx) || self.locked.is_some() {
            return;
        }
        match command {
            Command::Find => self.find(window, cx),
            _ if self.finder.is_some() => return,
            Command::Beside => self.find_beside(window, cx),
            Command::Other if self.beside.is_some() => self.go_side(!self.on_side, window, cx),
            Command::OpenFile => self.pick(Pick::File, cx),
            Command::Quit => window.remove_window(),
            Command::Fullscreen => window.toggle_fullscreen(),
            Command::Shortcuts => self.go_shortcuts(window, cx),
            Command::Preferences => self.go_settings(window, cx),
            Command::Rail => self.dock(false, window, cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

/// A click presses a button but does not leave the keys with it, so that Space
/// still turns the page. Panels keep clicks from the elements behind them, but
/// not from the window.
fn listen(this: gpui::WeakEntity<Recto>, window: &mut Window) {
    window.on_mouse_event(move |event: &gpui::MouseDownEvent, phase, window, cx| {
        if phase != gpui::DispatchPhase::Capture {
            return;
        }
        let (this, x) = (this.clone(), f32::from(event.position.x));
        window.defer(cx, move |window, cx| {
            _ = this.update(cx, |this, cx| {
                this.touched(x, window, cx);
                if !this.is_typing(window, cx) {
                    let ground = this.ground(cx);
                    window.focus(&ground, cx);
                }
            });
        });
    });
}

impl Render for Recto {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        self.stay_awake(cx);
        let scale = window.scale_factor();
        let settings = &self.reader.read(cx).settings;
        let (accent, glow, warmth) = (settings.accent, settings.glow, settings.warmth);
        let (theme, rail) = (settings.theme.clone(), if self.view == View::Book { settings.rail_in_book } else { settings.rail });
        let is_empty = self.home.read(cx).library.books.is_empty();
        let docks = rail && !is_empty && f32::from(window.viewport_size().width) >= ROOMY;
        let (goal, turns) = (if docks { 1.0 } else { 0.0 }, self.railed != Some(self.view));
        if turns {
            // Another page is laid out for the rail at once, and fades in.
            self.arrives = self.side.target() != goal;
            self.side = Glide::still(goal);
            // Until the books are known, it has not been anywhere.
            self.railed = self.home.read(cx).is_known.then_some(self.view);
        }
        self.side.glide(goal, LONG, !cx.reduce_motion());
        bar::dock(docks && self.side.is_done(now), self.side.at(now), self.view != View::Book);
        // The look of the text stays at the right, if the page keeps enough.
        let wide = f32::from(window.viewport_size().width) - if docks { bar::RAIL } else { 0.0 };
        let (has_room, keeps) = (wide >= ROOMY - 60.0, self.reader.read(cx).settings.look_in_book);
        bar::keep_look(self.view == View::Book && has_room && keeps);
        if bar::is_docked() && self.floats(cx).0 {
            // It stays where it was, now beside the page.
            self.hold(0.0, cx);
        }
        theme::choose(accent, glow, warmth);
        theme::fade(None);
        let plain = palette(&theme, window.appearance());
        let light = self.home.update(cx, |home, cx| {
            let book = home.current(cx).map(|index| home.library.books[index].id)?;
            home.light(book, plain, scale)
        });
        if light != self.light {
            self.light = light;
            self.dawn = Glide::still(0.0);
            self.dawn.glide(1.0, LONG, !cx.reduce_motion());
        }
        theme::shine(self.light.map(|light| (light, self.dawn.at(now))));
        // Another theme or accent comes over the old one, instead of at once.
        let goal = palette(&theme, window.appearance());
        if self.shown.is_some_and(|shown| (shown.name, shown.accent) != (goal.name, goal.accent)) {
            self.before = self.seen_colors;
            self.turned = Glide::still(0.0);
            self.turned.glide(1.0, MEDIUM, !cx.reduce_motion());
        }
        self.shown = Some(goal);
        theme::fade(self.before.map(|before| (before, self.turned.at(now))));
        let colors = palette(&theme, window.appearance());
        self.seen_colors = Some(colors);
        if [&self.coming, &self.dawn, &self.side, &self.turned, &self.finder_seen].iter().any(|glide| !glide.is_done(now)) {
            window.request_animation_frame();
        }
        let view = match self.view {
            View::Book => {
                let split = self.is_split(window);
                self.reader.update(cx, |reader, _| reader.half = if split { Half::First } else { Half::Whole });
                match &self.beside {
                    Some(beside) => {
                        // Alone in a small window it has all of it.
                        beside.reader.update(cx, |reader, _| reader.half = if split { Half::Second } else { Half::Whole });
                        if !beside.joins.is_done(now) {
                            window.request_animation_frame();
                        }
                        let place = |half, reader: &Entity<Reader>| {
                            let room = Room::of(half, window);
                            div().absolute().top_0().h_full().left(px(room.from)).w(px(room.to - room.from)).overflow_hidden().child(reader.clone())
                        };
                        match split {
                            true => div().size_full().relative().child(place(Half::First, &self.reader))
                                .child(place(Half::Second, &beside.reader).opacity(beside.joins.at(now))).into_any_element(),
                            false => self.active().clone().into_any_element(),
                        }
                    }
                    None => self.reader.clone().into_any_element(),
                }
            }
            view => self.plain_view(view),
        };
        let come = self.coming.at(now);
        if self.coming.is_done(now) {
            (self.bloom, self.leaving) = (None, None);
        }
        let away = self.bloom.as_ref().map(|bloom| bloom.book);
        self.home.update(cx, |home, _| home.away = away);
        // The old page is almost gone before the new one is there, so that two
        // are never read on top of each other.
        let old = self.leaving.filter(|_| come < 0.36).map(|view| div().absolute().inset_0().opacity(1.0 - during(come, 0.0, 0.36)).child(self.plain_view(view)));
        let (seen, rises) = match &self.bloom {
            Some(_) => (during(come, 0.45, 0.9), 0.0),
            // A book does not move under the eyes.
            None => (during(come, if old.is_some() || self.leaving.is_some() { 0.3 } else { 0.0 }, 1.0), if self.view == View::Book { 0.0 } else { 12.0 * (1.0 - come) }),
        };
        let bloom = self.bloom.as_ref().map(|bloom| {
            let (all, left, top) = (window.viewport_size(), bar::left(window) + bar::pushed(window), bar::top(window));
            let sheet = gpui::Bounds::from_corners(gpui::point(px(left), px(top)), gpui::point(all.width - px(bar::right(window)), all.height - px(bar::frame(window))));
            bloom.show(come, sheet, colors)
        });
        let finder = self.finder.clone().or_else(|| self.finder_gone.clone()).inspect(|finder| {
            let seen = self.finder_seen.at(now);
            finder.update(cx, |finder, _| finder.seen = seen);
        });
        if self.finder_seen.is_done(now) {
            self.finder_gone = None;
        }
        // One sidebar, beside the page or over it, for a book and for all else.
        let float = if self.view == View::Book { self.active().clone().update(cx, |reader, _| reader.floats().glide) } else { self.float.glide };
        if !float.is_done(now) {
            window.request_animation_frame();
        }
        let (over, out) = (float.at(now), bar::out());
        let places = (out > 0.0 || over > 0.0).then(|| {
            let spot = match self.view {
                View::Desk => Spot::Desk,
                View::Reading => Spot::Reading,
                View::Study if self.study.read(cx).subject == Subject::Notes => Spot::Notes,
                View::Study => Spot::Search,
                View::Book | View::Shortcuts | View::Settings => Spot::Settings,
            };
            let scroll = self.rail.clone();
            if self.view == View::Book {
                self.active().clone().update(cx, |reader, cx| reader.sidebar(colors, cx))
            } else {
                Some(self.home.update(cx, |home, cx| home.places(spot, &scroll, colors, scale, cx)))
            }
        });
        let places = places.flatten().map(|inside| {
            let (seen, lies) = (over.max(out), over > 0.0);
            // On its way beside the page it loses its edge.
            let edge = if lies { FRAME * (1.0 - out) } else { 0.0 };
            inside.tab_group().tab_index(-1).tab_stop(false).absolute().left(px(edge + (seen - 1.0) * (bar::RAIL + 2.0 * FRAME))).top(px(bar::top(window).max(FRAME))).bottom(px(FRAME)).w(px(bar::RAIL))
                .opacity(if self.arrives { self.coming.at(now) } else { 1.0 })
                .when(lies, |side| side.occlude().rounded(px(12.0)).bg(color(colors.surface)).border_1().border_color(color(colors.line).opacity(1.0 - out)).when(out < 1.0, |side| side.shadow_lg()))
        });
        let look = (self.view == View::Book).then(|| {
            self.active().clone().update(cx, |reader, cx| {
                let glide = reader.look_floats().glide;
                let (over, is_docked) = (glide.at(now), bar::looks());
                if !glide.is_done(now) {
                    window.request_animation_frame();
                }
                (over > 0.0 || is_docked).then(|| {
                    let away = if is_docked { 0.0 } else { FRAME + (over - 1.0) * (bar::LOOK + 2.0 * FRAME) };
                    reader.look(has_room, colors, cx).tab_group().tab_index(-1).tab_stop(false).absolute().right(px(away)).top(px(bar::top(window).max(FRAME))).bottom(px(FRAME)).w(px(bar::LOOK))
                        .when(!is_docked, |side| side.occlude().rounded(px(12.0)).bg(color(colors.surface)).border_1().border_color(color(colors.line)).shadow_lg())
                })
            })
        });
        let look = look.flatten();
        // Where it can be called from, when it is away. A book keeps its page to itself.
        let calls = (self.view != View::Book && out == 0.0 && over == 0.0 && !is_empty).then(|| {
            page::icon("call sidebar", "sidebar", "Sidebar", false, colors).absolute().left(px(FRAME + 10.0)).top(px(bar::top(window) + 8.0)).on_click(cx.listener(|this, _, window, cx| this.dock(false, window, cx)))
        });
        if self.home.read(cx).is_marking(now) {
            window.request_animation_frame();
        }
        let this = cx.weak_entity();
        let own = bar::needed(window);
        if self.is_round != own.is_some() {
            self.is_round = own.is_some();
            // What is outside the round corners.
            window.set_background_appearance(if self.is_round { WindowBackgroundAppearance::Transparent } else { WindowBackgroundAppearance::Opaque });
        }
        let is_free = own.is_some_and(|tiling| !tiling.is_tiled() && !window.is_maximized());
        div().size_full().relative().bg(color(colors.surface)).text_color(color(colors.ink)).font_family(FAMILIES[1].1)
            .when(is_free, |all| all.rounded(px(bar::ROUND)))
            .capture_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(Self::moved))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                paths.paths().first().cloned().into_iter().for_each(|path| this.open(path, cx));
            }))
            .child(canvas(|_, _, _| (), move |_, _, window, _| {
                listen(this, window);
                press::listen(window);
            }).absolute().size_0())
            .children(old)
            .child(div().absolute().top(px(rises)).left(px(bar::pushed(window))).size_full().opacity(seen).child(view))
            .children(bloom).children(calls).children(places).children(look)
            .children(self.elsewhere.filter(|_| self.view == View::Book && self.message.is_none()).map(|(place, progress)| {
                let word = |id: &'static str| div().id(id).press(id, colors).px(px(10.0)).h(px(36.0)).flex().items_center().rounded(px(6.0)).cursor(gpui::CursorStyle::PointingHand)
                    .hover(|word| word.bg(color(colors.line).opacity(0.7))).child(id);
                let seen = arrive("elsewhere comes", MEDIUM, window, cx);
                div().absolute().opacity(seen).bottom(px(10.0 - 14.0 * (1.0 - seen))).left_0().right_0().flex().justify_center().px(px(20.0)).child(
                    div().id("elsewhere").occlude().max_w(px(520.0)).pl(px(18.0)).pr(px(8.0)).py(px(6.0)).rounded(px(8.0)).bg(color(colors.surface)).border_1()
                        .border_color(color(colors.line)).shadow_md().text_size(px(14.0)).flex().items_center().gap(px(6.0))
                        .child(div().mr(px(8.0)).child(format!("On another device you are at {:.0}%.", progress * 100.0)))
                        .child(word("Go there").text_color(color(colors.accent)).on_click(cx.listener(move |this, _, _, cx| {
                            this.elsewhere = None;
                            this.reader.update(cx, |reader, cx| reader.show_place(place, "", cx));
                            cx.notify();
                        })))
                        .child(word("Stay").text_color(color(colors.muted)).on_click(cx.listener(|this, _, _, cx| {
                            this.elsewhere = None;
                            cx.notify();
                        }))),
                )
            }))
            .children(self.review.as_ref().map(|(review, _)| review.clone()).map(|review| {
                let seen = arrive(("review comes", review.entity_id()), LONG, window, cx);
                div().id("review over all").absolute().inset_0().opacity(seen).occlude().when(is_free, |all| all.rounded(px(bar::ROUND)).overflow_hidden()).child(review)
            }))
            .children(self.card.as_ref().map(|(card, _)| card.clone()).map(|card| {
                card.update(cx, |card, _| card.colors = colors);
                let seen = arrive(("card comes", card.entity_id()), MEDIUM, window, cx);
                div().id("card behind").absolute().inset_0().opacity(seen).flex().items_center().justify_center().occlude().bg(color(colors.surface).opacity(0.94))
                    .on_click(cx.listener(|this, _, window, cx| this.close_card(window, cx)))
                    .child(div().id("card itself").mt(px(16.0 * (1.0 - seen))).on_click(|_, _, cx| cx.stop_propagation()).child(card))
            }))
            .children(self.message.clone().map(|text| {
                let seen = arrive("message comes", MEDIUM, window, cx);
                div().absolute().opacity(seen).bottom(px(48.0 - 14.0 * (1.0 - seen))).left_0().right_0().flex().justify_center().px(px(20.0)).child(
                    div().id("message").role(Role::Alert).aria_label(text.clone()).max_w(px(520.0)).px(px(18.0)).py(px(12.0)).rounded(px(8.0)).bg(color(colors.ink))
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
                let seen = arrive("lock comes", SHORT, window, cx);
                div().id("locked").absolute().inset_0().opacity(seen).flex().justify_center().occlude().bg(color(colors.paper).opacity(0.7))
                    .on_click(cx.listener(|this, _, window, cx| this.leave_locked(window, cx)))
                    .child(
                        div().id("locked-card").mt(px(140.0)).h_auto().self_start().w(px(420.0)).max_w(relative(0.92)).p(px(24.0)).rounded(px(12.0))
                            .bg(color(colors.surface)).border_1().border_color(color(colors.line)).shadow_lg()
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .child(div().font_family(FAMILIES[0].1).text_size(px(20.0)).truncate().child(name))
                            .child(div().mt(px(6.0)).mb(px(18.0)).text_size(px(13.0)).text_color(color(if locked.wrong { colors.accent } else { colors.muted })).child(says))
                            .child(crate::page::field(colors, locked.field.clone()).h(px(44.0))),
                    )
            }))
            .children(finder)
            // Someone falls asleep.
            .children(Some(self.active().read(cx).darkness()).filter(|dark| *dark > 0.0 && self.view == View::Book).map(|dark| div().absolute().inset_0().bg(gpui::black().opacity(dark * 0.96))))
            .children(own.map(|_| bar::bar(colors, window, cx)))
            .when(is_free, |all| {
                all.child(div().absolute().inset_0().rounded(px(bar::ROUND)).border_1().border_color(color(colors.line)))
                    .children(bar::edges(own.unwrap_or_default()))
            })
    }
}

/// Asks for a book before the window is there, so that both are ready together.
pub fn ask_early(asks: &Sender<Ask>, path: PathBuf, counts: bool) {
    _ = asks.send(Ask::Open { path, password: None, counts });
}

fn pictures() -> PathBuf {
    let folder = std::env::home_dir().unwrap_or_default().join("Pictures");
    Some(folder).filter(|folder| folder.is_dir()).unwrap_or_else(documents)
}

/// Where files are likely to be wanted.
fn documents() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_default();
    Some(home.join("Documents")).filter(|folder| folder.is_dir()).unwrap_or(home)
}
