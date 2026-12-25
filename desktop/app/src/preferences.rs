//! The settings: how reading looks, with a page that shows it, how pages turn,
//! and the library with its folders, phone and backup.

use gpui::{Context, Entity, EventEmitter, FocusHandle, KeyDownEvent, MouseButton, Render, Role, ScrollHandle, Window, div, prelude::*, px, relative};

use crate::bar::{frame, left, top};
use crate::controls::Controls;
use crate::home::Home;
use crate::keys::{Command, Group};
use crate::mark::{Shape, Track};
use crate::motion::{MEDIUM, arrive};
use crate::page;
use crate::press::scroller;
use crate::reader::Reader;
use crate::settings::{FAMILIES, NAME, data_folder};
use crate::theme::{Palette, color, palette};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Look,
    Pages,
    Library,
    About,
}

const TABS: [(Tab, &str); 4] = [(Tab::Look, "Look"), (Tab::Pages, "Pages"), (Tab::Library, "Library"), (Tab::About, "About")];

pub enum Choice {
    Keys,
    Leave,
}

pub struct Preferences {
    pub focus: FocusHandle,
    reader: Entity<Reader>,
    home: Entity<Home>,
    pub tab: Tab,
    scroll: ScrollHandle,
}

impl EventEmitter<Choice> for Preferences {}

impl Preferences {
    pub fn new(reader: Entity<Reader>, home: Entity<Home>, cx: &mut Context<Self>) -> Self {
        // It tells of the folders and of syncing, and hears of the settings too.
        cx.observe(&home, |_, _, cx| cx.notify()).detach();
        Self { focus: cx.focus_handle(), reader, home, tab: Tab::Look, scroll: ScrollHandle::new() }
    }

    pub fn show(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.tab = tab;
            self.scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        }
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let command = self.reader.read(cx).settings.keys.command(Group::Pages, &event.keystroke);
        if event.keystroke.key != "escape" && command != Some(Command::Leave) {
            return;
        }
        cx.emit(Choice::Leave);
        cx.stop_propagation();
    }

    /// A page as it will be.
    fn sample(&self, controls: &Controls, colors: Palette, wide: f32) -> gpui::Div {
        let settings = &controls.settings;
        let family = crate::fonts::family(settings.family);
        let measure = (settings.em() * settings.size as f32).min(wide - 64.0);
        let text = |text: &'static str| div().text_size(px(settings.size as f32)).line_height(relative(settings.line())).child(text);
        div().w(px(wide)).h(px(520.0)).overflow_hidden().rounded(px(12.0)).bg(color(colors.surface)).p(px(12.0)).child(
            div().size_full().overflow_hidden().rounded(px(8.0)).bg(color(colors.paper)).shadow_md().pt(px(34.0)).flex().justify_center().font_family(family).child(
                div().w(px(measure)).flex().flex_col().gap(px(settings.size as f32 * 0.8))
                    .child(div().text_center().text_size(px(settings.size as f32 * 1.35)).child("Chapter One"))
                    .child(text("It is a truth universally acknowledged, that a single man in possession of a good fortune, must be in want of a wife."))
                    .child(text("However little known the feelings or views of such a man may be on his first entering a neighbourhood, this truth is so well fixed in the minds of the surrounding families, that he is considered as the rightful property of some one or other of their daughters."))
                    .child(div().text_color(color(colors.accent)).child(text("“My dear Mr. Bennet,” said his lady to him one day.").italic())),
            ),
        )
    }

    fn look(&self, controls: &Controls, colors: Palette, content: f32) -> gpui::Div {
        let is_wide = content >= 780.0;
        let shown = if is_wide { (content * 0.42).min(460.0) } else { content };
        let choices = div().flex().flex_col().gap(px(42.0))
            .child(part("Theme", colors).child(controls.themes()))
            .child(part("Color", colors).child(controls.accents()).child(div().mt(px(8.0)).max_w(px(420.0)).child(controls.glow()).child(controls.warmth())))
            .child(part("Font", colors).child(controls.fonts()))
            .child(part("Text", colors).child(div().max_w(px(420.0)).child(controls.sizes())));
        div().flex().gap(px(56.0)).map(|both| if is_wide { both.child(choices.flex_1().min_w_0()) } else { both.flex_col().child(self.sample(controls, colors, shown).h(px(260.0))).child(choices) })
            .when(is_wide, |both| both.child(div().w(px(shown)).flex_none()))
    }

    fn pages(&self, controls: &Controls, colors: Palette) -> gpui::Div {
        div().flex().flex_col().gap(px(42.0)).max_w(px(460.0))
            .child(part("Turning", colors).child(controls.turning()))
            .child(part("Books of text", colors).child(controls.habits()))
            .child(part("PDFs", colors).child(controls.print()).child(controls.crop()))
            .child(part("Screen", colors).child(controls.awake()))
    }

    fn about(&self, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let said = |text: String| div().text_size(px(14.0)).line_height(relative(1.6)).text_color(color(colors.muted)).child(text);
        let fonts = FAMILIES.map(|(_, family, _)| family).join(", ");
        div().flex().flex_col().gap(px(42.0)).max_w(px(560.0))
            .child(part(NAME, colors).child(said(format!("Version {}. Free software under the AGPL. It never goes online: your books, notes and reading time stay on this computer, and go to your phone only through the folder you choose.", env!("CARGO_PKG_VERSION")))))
            .child(part("Where things are", colors).child(said(data_folder().to_string_lossy().into_owned()))
                .child(page::choice("reveal data", "Show the folder", Some("folder"), false, colors).ml(px(-12.0)).justify_start().on_click(cx.listener(|_, _, _, cx| cx.reveal_path(&data_folder())))))
            .child(part("Fonts", colors).child(said(format!("{fonts}. All under the SIL Open Font License."))))
    }
}

/// A part of the page, under its name.
pub fn part(name: &'static str, colors: Palette) -> gpui::Div {
    div().child(div().mb(px(14.0)).font_family(FAMILIES[0].1).text_size(px(20.0)).text_color(color(colors.ink)).child(name))
}

impl Render for Preferences {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = self.reader.read(cx).settings.clone();
        let colors = palette(&settings.theme, window.appearance());
        let controls = Controls { reader: self.reader.clone(), settings, colors, is_large: true };
        let content = page::content(window);
        let track = Track::default();
        let mut tabs = div().relative().child(track.mark("tabs", Shape::Plate, color(colors.paper))).mt(px(14.0)).ml(px(-12.0)).flex().flex_wrap().gap(px(4.0));
        for (tab, name) in TABS {
            tabs = tabs.child(page::marked_choice(name, name, None, tab == self.tab, &track, colors).on_click(cx.listener(move |this, _, _, cx| this.show(tab, cx))));
        }
        let tabs = tabs.child(page::choice("Keyboard", "Keyboard", None, false, colors).on_click(cx.listener(|_, _, _, cx| cx.emit(Choice::Keys))));
        let body = match self.tab {
            Tab::Look => self.look(&controls, colors, content),
            Tab::Pages => self.pages(&controls, colors),
            Tab::Library => self.home.update(cx, |home, cx| home.keeping(colors, content, cx)),
            Tab::About => self.about(colors, cx),
        };
        let seen = arrive(("tab", self.tab as usize), MEDIUM, window, cx);
        // The page that shows it stays where it is while the choices scroll.
        let shows = (self.tab == Tab::Look && content >= 780.0).then(|| {
            div().absolute().top(px(34.0)).left_0().right_0().child(page::centered(content, div().flex().justify_end().child(self.sample(&controls, colors, (content * 0.42).min(460.0)))))
        });
        let frame = frame(window);
        div().size_full().p(px(frame)).pl(px(left(window))).pt(px(top(window))).track_focus(&self.focus).id("settings-page").role(Role::Group).aria_label("Settings").on_key_down(cx.listener(Self::key)).child(
            div().size_full().flex().flex_col()
                .on_mouse_down(MouseButton::Navigate(gpui::NavigationDirection::Back), cx.listener(|_, _, _, cx| cx.emit(Choice::Leave)))
                .child(page::centered(content, div().child(page::title("Settings", content)).child(tabs)).flex_none().pt(px(52.0)).pb(px(22.0)))
                .child(
                    page::sheet(colors, window).relative().flex_1().min_h_0().overflow_hidden()
                        // Behind, so that the choices scroll wherever the pointer is.
                        .children(shows)
                        .child(scroller("settings", &self.scroll).size_full().pt(px(34.0)).pb(px(64.0)).child(page::centered(content, body).opacity(seen))),
                ),
        )
    }
}
