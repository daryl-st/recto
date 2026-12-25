//! A passage on a card, to keep as a picture or to send to someone. Nothing
//! leaves the computer by itself.

use std::sync::Arc;

use gpui::{ClipboardItem, Context, CursorStyle, EventEmitter, FocusHandle, KeyDownEvent, Render, RenderImage, SharedString, Task, Window, div, img, prelude::*, px};
use image::RgbaImage;

use crate::home::shown_title;
use crate::page;
use crate::picture::{Letters, Picture};
use crate::press::Button;
use crate::settings::FAMILIES;
use crate::theme::{PALETTES, Palette, color};
use crate::worker::on_screen;

/// A passage, and the book it comes from. A note goes with the text, not on
/// the card.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Quote {
    pub text: String,
    pub title: String,
    pub author: String,
    pub note: String,
}

impl Quote {
    pub fn said(&self) -> String {
        let source: Vec<String> = [shown_title(&self.title), self.author.clone()].into_iter().filter(|part| !part.trim().is_empty()).collect();
        let source = if source.is_empty() { String::new() } else { format!("— {}", source.join(", ")) };
        [self.text.trim(), self.note.trim(), &source].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n\n")
    }
}

const WIDTH: u32 = 1080;
const HEIGHT: u32 = 1350;
/// The longest passage a card holds before it is cut short.
const LONGEST: usize = 640;

/// Spaces tidied, paragraphs kept, and a long passage cut at a word. One from
/// the middle of a sentence says so at that end.
pub fn shortened(text: &str) -> String {
    let lines = text.lines().map(|line| line.replace('\u{fffc}', "").split_whitespace().collect::<Vec<_>>().join(" ")).filter(|line| !line.is_empty());
    let mut tidy = lines.collect::<Vec<_>>().join("\n");
    if let Some((end, _)) = tidy.char_indices().nth(LONGEST) {
        let cut = tidy[..end].rfind(' ').filter(|cut| *cut > end / 2).unwrap_or(end);
        tidy.truncate(cut);
    }
    let tidy = tidy.trim_end_matches([',', ';', ':', ' ', '—', '-']).trim_start_matches([',', ';', ':', ')', ' ']);
    let (Some(first), Some(last)) = (tidy.chars().next(), tidy.chars().last()) else { return String::new() };
    format!("{}{tidy}{}", if first.is_lowercase() { "…" } else { "" }, if ".!?…\"”’)".contains(last) { "" } else { "…" })
}

/// Draws the card in these colors.
pub fn draw(quote: &Quote, colors: Palette) -> RgbaImage {
    const MARGIN: f32 = 112.0;
    let (serif, sans) = (FAMILIES[0].1, FAMILIES[1].1);
    let mut card = Picture::new(WIDTH, HEIGHT, colors.paper, colors.paper);
    let width = WIDTH as f32 - 2.0 * MARGIN;
    // A large quotation mark, the only ornament.
    card.write("“", MARGIN - 12.0, 300.0, Letters { bold: true, ..Letters::new(serif, 220.0, colors.accent) }, width, 0.0);
    // As large as fits between the mark and the title.
    let (top, room) = (330.0, HEIGHT as f32 - 340.0 - 330.0);
    let text = shortened(&quote.text);
    let mut letters = Letters::new(serif, 66.0, colors.ink);
    let mut page = card.set(&text, letters, width, 1.32);
    while page.tall > room && letters.size > 34.0 {
        letters.size -= 2.0;
        page = card.set(&text, letters, width, 1.32);
    }
    page.runs.retain(|run| run.baseline < room);
    card.page(&page, MARGIN, top + (room - page.tall).max(0.0) / 3.0, letters);
    // A short line, then where it comes from.
    let rule = HEIGHT as f32 - 290.0;
    card.bar(gpui::Bounds::new(gpui::point(MARGIN, rule - 2.0), gpui::size(72.0, 4.0)), 0.0, colors.accent, 1.0);
    card.write(&shown_title(&quote.title), MARGIN, rule + 66.0, Letters { italic: true, ..Letters::new(serif, 40.0, colors.ink) }, width, 0.0);
    if !quote.author.trim().is_empty() {
        card.write(&quote.author, MARGIN, rule + 116.0, Letters::new(sans, 32.0, colors.muted), width, 0.0);
    }
    card.sign(serif, colors.muted);
    card.done()
}

pub enum Card {
    Close,
    /// Under this name.
    Save(Arc<RgbaImage>, String),
}

/// The card on the screen, with the colors it can have.
pub struct QuoteCard {
    pub focus: FocusHandle,
    /// Of the window.
    pub colors: Palette,
    quote: Quote,
    looks: Vec<Palette>,
    look: usize,
    picture: Option<(Arc<RgbaImage>, Arc<RenderImage>)>,
    is_copied: bool,
    _draws: Task<()>,
}

impl EventEmitter<Card> for QuoteCard {}

/// Paper, Sepia, Linen, Sage, Rose, Mist, and dark ones, as on the phone.
const LOOKS: [&str; 11] = ["Paper", "Sepia", "Linen", "Sage", "Rose", "Mist", "Dusk", "Cocoa", "Forest", "Ember", "Night"];

impl QuoteCard {
    pub fn new(quote: Quote, colors: Palette, cx: &mut Context<Self>) -> Self {
        let others = LOOKS.iter().filter(|name| **name != colors.name).filter_map(|name| PALETTES.into_iter().find(|palette| palette.name == *name));
        let looks = std::iter::once(colors).chain(others).collect();
        let mut this = Self { focus: cx.focus_handle(), colors, quote, looks, look: 0, picture: None, is_copied: false, _draws: Task::ready(()) };
        this.draw(cx);
        this
    }

    fn draw(&mut self, cx: &mut Context<Self>) {
        let (quote, colors) = (self.quote.clone(), self.looks[self.look]);
        let work = cx.background_executor().spawn(async move {
            let picture = draw(&quote, colors);
            (Arc::new(picture.clone()), on_screen(picture))
        });
        self._draws = cx.spawn(async move |this, cx| {
            let picture = work.await;
            _ = this.update(cx, |this, cx| {
                this.picture = Some(picture);
                cx.notify();
            });
        });
    }

    fn choose(&mut self, look: usize, cx: &mut Context<Self>) {
        self.look = look.min(self.looks.len() - 1);
        self.draw(cx);
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if let Some((picture, _)) = &self.picture {
            let name: String = shown_title(&self.quote.title).chars().filter(|letter| letter.is_alphanumeric() || *letter == ' ').take(60).collect();
            cx.emit(Card::Save(picture.clone(), format!("{}.png", if name.trim().is_empty() { "Quote" } else { name.trim() })));
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(self.quote.said()));
        self.is_copied = true;
        cx.notify();
    }

    pub fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keys = event.keystroke.modifiers;
        match event.keystroke.key.as_str() {
            "escape" => cx.emit(Card::Close),
            "left" => self.choose(self.look.saturating_sub(1), cx),
            "right" => self.choose(self.look + 1, cx),
            "enter" => self.save(cx),
            "s" if keys.control => self.save(cx),
            "c" if keys.control => self.copy(cx),
            _ => {}
        }
    }
}

impl Render for QuoteCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.colors;
        let high = (f32::from(window.viewport_size().height) - 210.0).clamp(180.0, 640.0);
        let look = self.looks[self.look];
        let mut swatches = div().flex().justify_center().flex_wrap();
        for (index, look) in self.looks.iter().enumerate() {
            let is_chosen = index == self.look;
            swatches = swatches.child(
                div().id(("card look", index)).press(SharedString::from(format!("{} colors", look.name)), colors).aria_selected(is_chosen).size(px(36.0)).flex().items_center().justify_center().cursor(CursorStyle::PointingHand)
                    .child(div().size(px(24.0)).rounded_full().bg(color(look.paper)).flex().items_center().justify_center()
                        .border(px(if is_chosen { 2.0 } else { 1.0 })).border_color(color(if is_chosen { colors.accent } else { colors.line }))
                        .child(div().size(px(8.0)).rounded_full().bg(color(look.accent))))
                    .on_click(cx.listener(move |this, _, _, cx| this.choose(index, cx))),
            );
        }
        let picture = self.picture.as_ref().map(|(_, picture)| img(picture.clone()).size_full().rounded(px(10.0)));
        div().track_focus(&self.focus).flex().flex_col().items_center().gap(px(14.0))
            .child(div().h(px(high)).w(px(high * WIDTH as f32 / HEIGHT as f32)).rounded(px(10.0)).bg(color(look.paper)).shadow_lg().children(picture))
            .child(swatches)
            .child(
                div().flex().items_center().gap(px(6.0))
                    .child(div().id("save picture").press("Save picture", colors).h(px(38.0)).px(px(18.0)).flex().items_center().rounded(px(8.0)).cursor(CursorStyle::PointingHand).text_size(px(14.0))
                        .bg(color(colors.accent)).text_color(color(colors.on_accent)).child("Save picture").on_click(cx.listener(|this, _, _, cx| this.save(cx))))
                    .child(page::choice("copy text", if self.is_copied { "Copied" } else { "Copy text" }, None, false, colors).h(px(38.0)).text_size(px(14.0)).on_click(cx.listener(|this, _, _, cx| this.copy(cx))))
                    .child(page::choice("close card", "Close", None, false, colors).h(px(38.0)).text_size(px(14.0)).on_click(cx.listener(|_, _, _, cx| cx.emit(Card::Close)))),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_passage_is_tidied_and_cut_at_a_word() {
        assert_eq!(shortened("  and  so\nit went, "), "…and so\nit went…");
        assert_eq!(shortened("“Whole.”"), "“Whole.”");
        assert_eq!(shortened(" \n "), "");
        let long = shortened(&"word ".repeat(400));
        assert!(long.chars().count() <= LONGEST + 2 && long.ends_with("word…"));
    }

    #[test]
    fn a_card_is_drawn_in_its_colors() {
        let quote = Quote { text: "It is a truth universally acknowledged.".into(), title: "Pride and Prejudice ".repeat(9), author: "Jane Austen".into(), note: "Mine".into() };
        assert!(quote.said().ends_with("— Pride and Prejudice Pride and Prejudice Pride and Prejudice Pride and Prejudice Pride and Prejudice Pride and Prejudice Pride and Prejudice Pride and Prejudice Pride and Prejudice , Jane Austen"));
        let card = draw(&quote, PALETTES[0]);
        assert_eq!((card.width(), card.height(), card.get_pixel(2, 2).0), (WIDTH, HEIGHT, [0xFA, 0xF5, 0xEC, 255]));
        let dark = |rows: std::ops::Range<u32>| rows.flat_map(|y| (0..WIDTH).map(move |x| (x, y))).filter(|&(x, y)| card.get_pixel(x, y).0[0] < 90).count();
        // The passage, and the title below, which stays inside the margin.
        assert!(dark(330..1010) > 2000 && dark(1080..1150) > 500);
        assert!((1080..1150).all(|y| card.get_pixel(WIDTH - 100, y).0[0] > 200));
    }
}
