//! What the look of reading is chosen with, for the sidebar and the settings
//! page alike. Everything shows on the page at once.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{App, Bounds, ClickEvent, CursorStyle, DispatchPhase, Div, Entity, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Role, SharedString, Stateful, Window, canvas, div, fill, point, prelude::*, px, size};

use crate::mark::{Shape, Track};
use crate::motion::{SHORT, follow};
use crate::page;
use crate::press::Button;
use crate::fonts::{self, Font};
use crate::reader::{PickFonts, Reader};
use crate::settings::{FAMILIES, MEASURES, SIZES, SPACINGS, Settings, WARMEST, fonts_folder};
use crate::theme::{ACCENTS, GLOWS, PALETTES, Palette, accented, color};

thread_local! {
    /// The slider that is being pulled.
    static HELD: Cell<Option<&'static str>> = const { Cell::new(None) };
}

pub struct Controls {
    pub reader: Entity<Reader>,
    pub settings: Settings,
    pub colors: Palette,
    /// On the settings page there is more room.
    pub is_large: bool,
}

impl Controls {
    fn set(&self, change: impl Fn(&mut Settings) + 'static) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let (reader, is_large) = (self.reader.clone(), self.is_large);
        move |_, _, cx| reader.update(cx, |reader, cx| if is_large { reader.change_all(cx, &change) } else { reader.change(cx, &change) })
    }

    /// A name, what it is now, and a line to pull along.
    fn slider(&self, id: &'static str, now: String, at: usize, count: usize, set: fn(&mut Settings, usize)) -> Div {
        let colors = self.colors;
        let (last, is_large) = (count.saturating_sub(1).max(1), self.is_large);
        let edge: Rc<Cell<Bounds<Pixels>>> = Rc::default();
        let go = {
            let reader = self.reader.clone();
            move |to: usize, cx: &mut App| {
                if to != at {
                    reader.update(cx, |reader, cx| if is_large { reader.change_all(cx, |settings| set(settings, to)) } else { reader.change(cx, |settings| set(settings, to)) });
                }
            }
        };
        let step_at = move |x: Pixels, bounds: Bounds<Pixels>| {
            let part = (f32::from(x - bounds.origin.x) - KNOB / 2.0) / (f32::from(bounds.size.width) - KNOB).max(1.0);
            (part.clamp(0.0, 1.0) * last as f32).round() as usize
        };
        let (known, moving, keys) = (edge.clone(), go.clone(), go.clone());
        let drawing = canvas(move |bounds, _, _| known.set(bounds), move |bounds: Bounds<Pixels>, _, window, cx| {
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble && HELD.get() == Some(id) {
                    if event.pressed_button == Some(MouseButton::Left) { moving(step_at(event.position.x, bounds), cx) } else { HELD.set(None) }
                }
            });
            window.on_mouse_event(move |_: &MouseUpEvent, _, _, _| HELD.set(None));
            let (left, middle, wide) = (bounds.origin.x + px(KNOB / 2.0), bounds.center().y, bounds.size.width - px(KNOB));
            let bar = |to: f32, tone| fill(Bounds::new(point(left, middle - px(2.0)), size(wide * to, px(4.0))), tone).corner_radii(px(2.0));
            let part = follow((id, 0_usize), at as f32 / last as f32, SHORT, window, cx);
            window.paint_quad(bar(1.0, color(colors.line)));
            window.paint_quad(bar(part, color(colors.accent)));
            if is_large && count <= 8 {
                for step in 0..count {
                    let tone = if step as f32 / last as f32 <= part + 0.01 { color(colors.accent) } else { color(colors.muted).opacity(0.55) };
                    let middle = point(left + wide * (step as f32 / last as f32) - px(3.0), middle - px(3.0));
                    window.paint_quad(fill(Bounds::new(middle, size(px(6.0), px(6.0))), tone).corner_radii(px(3.0)));
                }
            }
            let knob = |across: f32| Bounds::centered_at(point(left + wide * part, middle), size(px(across), px(across)));
            window.paint_quad(fill(knob(KNOB), color(colors.accent)).corner_radii(px(KNOB / 2.0)));
            window.paint_quad(fill(knob(KNOB - 8.0), color(colors.on_accent)).corner_radii(px(KNOB / 2.0 - 4.0)));
        });
        let named = div().text_size(px(13.0)).text_color(color(colors.muted));
        let line =
                div().id(id).press(format!("{id}, {now}"), colors).active(|slider| slider.opacity(1.0)).role(Role::Slider).h(px(30.0)).w_full().cursor(CursorStyle::PointingHand)
                    .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, cx| {
                        HELD.set(Some(id));
                        go(step_at(event.position.x, edge.get()), cx);
                        cx.stop_propagation();
                    })
                    .on_key_down(move |event, _, cx| {
                        let to = match event.keystroke.key.as_str() {
                            "right" | "up" => (at + 1).min(last),
                            "left" | "down" => at.saturating_sub(1),
                            _ => return,
                        };
                        keys(to, cx);
                        cx.stop_propagation();
                    })
                    .child(drawing.size_full());
        div().pt(px(if is_large { 10.0 } else { 16.0 })).child(div().flex().text_size(px(14.0)).child(div().flex_1().child(id)).child(named.child(now))).child(line)
    }

    pub fn switch(&self, name: &'static str, on: bool, flip: impl Fn(&mut Settings) + 'static) -> Stateful<Div> {
        let colors = self.colors;
        div().id(name).press(name, colors).role(Role::Switch).aria_toggled(on.into()).h(px(40.0)).flex().items_center().text_size(px(14.0)).cursor(CursorStyle::PointingHand).child(div().flex_1().child(name))
            .child(
                canvas(|_, _, _| (), move |bounds: Bounds<Pixels>, _, window, cx| {
                    let part = follow((name, 0_usize), if on { 1.0 } else { 0.0 }, SHORT, window, cx);
                    window.paint_quad(fill(bounds, color(colors.line)).corner_radii(px(10.0)));
                    window.paint_quad(fill(bounds, color(colors.accent).opacity(part)).corner_radii(px(10.0)));
                    let knob = Bounds::new(bounds.origin + point(px(3.0 + 14.0 * part), px(3.0)), size(px(14.0), px(14.0)));
                    window.paint_quad(fill(knob, color(colors.paper)).corner_radii(px(7.0)));
                    window.paint_quad(fill(knob, color(colors.on_accent).opacity(part)).corner_radii(px(7.0)));
                }).w(px(34.0)).h(px(20.0)),
            )
            .on_click(self.set(flip))
    }

    /// Each theme as a small page of its own: the room, the paper and the ink.
    fn card(&self, theme: Palette, name: &'static str, half: Option<Palette>) -> Stateful<Div> {
        let colors = self.colors;
        let is_chosen = self.settings.theme == name;
        let (wide, tall) = if self.is_large { (92.0, 70.0) } else { (48.0, 40.0) };
        let family = crate::fonts::family(self.settings.family);
        let sheet = |theme: Palette| {
            let line = |part: f32, tone: u32, strength: f32| div().h(px(2.0)).w(gpui::relative(part)).rounded(px(1.0)).bg(color(tone).opacity(strength));
            div().flex_1().h_full().overflow_hidden().bg(color(theme.surface)).pt(px(if self.is_large { 9.0 } else { 6.0 })).pl(px(if self.is_large { 9.0 } else { 6.0 })).child(
                div().size_full().rounded_tl(px(4.0)).bg(color(theme.paper)).pl(px(if self.is_large { 9.0 } else { 5.0 })).pt(px(if self.is_large { 5.0 } else { 1.0 })).font_family(family).text_color(color(theme.ink))
                    .child(div().text_size(px(if self.is_large { 20.0 } else { 15.0 })).line_height(px(if self.is_large { 26.0 } else { 20.0 })).child(if half.is_some() && !self.is_large { "A" } else { "Aa" }))
                    .child(div().mt(px(2.0)).flex().flex_col().gap(px(3.0)).child(line(0.4, theme.accent, 1.0)).when(self.is_large, |lines| lines.child(line(0.8, theme.ink, 0.35)).child(line(0.65, theme.ink, 0.35)))),
            )
        };
        div().id(name).press(name, colors).role(Role::RadioButton).aria_toggled(is_chosen.into()).cursor(CursorStyle::PointingHand).group(name)
            .child(
                div().w(px(wide + 6.0)).h(px(tall + 6.0)).p(px(1.0)).rounded(px(11.0)).border_2().border_color(if is_chosen { color(colors.accent) } else { gpui::transparent_black() })
                    .when(!is_chosen, |ring| ring.group_hover(name, |ring| ring.border_color(color(colors.muted).opacity(0.45))))
                    .child(div().size_full().rounded(px(8.0)).overflow_hidden().border_1().border_color(color(colors.muted).opacity(0.28)).flex().child(sheet(theme)).children(half.map(sheet))),
            )
            .when(self.is_large, |card| card.child(div().mt(px(5.0)).text_center().text_size(px(12.0)).text_color(color(if is_chosen { colors.ink } else { colors.muted })).child(name)))
            .on_click(self.set(move |settings| settings.theme = name.into()))
    }

    /// The light ones, the dark ones, and the one that is whichever the desktop is.
    pub fn themes(&self) -> Div {
        let of = |is_dark: bool| PALETTES.into_iter().filter(move |theme| theme.dark == is_dark);
        let row = || div().flex().flex_wrap().when(self.is_large, |row| row.gap(px(12.0))).when(!self.is_large, |row| row.ml(px(-3.0)).gap_y(px(2.0)));
        let light = row().children(of(false).map(|theme| self.card(theme, theme.name, None)));
        let dark = row().children(of(true).map(|theme| self.card(theme, theme.name, None)));
        let auto = PALETTES.iter().find(|theme| theme.name == "Dusk").copied();
        let said = |text: &'static str| div().flex_1().min_w_0().text_size(px(12.0)).line_height(px(17.0)).text_color(color(self.colors.muted)).child(text);
        div().flex().flex_col().gap(px(if self.is_large { 18.0 } else { 10.0 })).child(light).child(dark)
            .child(div().flex().items_center().gap(px(12.0)).when(!self.is_large, |row| row.ml(px(-3.0))).child(self.card(PALETTES[0], "Auto", auto)).child(said("Light by day and dark at night, as your desktop is.")))
    }

    /// The light themes or the dark ones as discs of their paper, six in a row.
    pub fn papers(&self, asked: Option<bool>) -> Div {
        let (colors, is_auto) = (self.colors, self.settings.theme == "Auto");
        // Nothing to choose from while the desktop does it.
        let shown = asked.or((!is_auto).then_some(colors.dark));
        let kinds = Track::default();
        let kind = |name: &'static str, kind: Option<bool>| {
            let reader = self.reader.clone();
            page::marked_word(name, name, shown == kind, &kinds, colors).h(px(32.0)).on_click(move |_, _, cx| reader.update(cx, |reader, cx| {
                reader.shows_dark = kind;
                if kind.is_none() {
                    reader.change(cx, |settings| settings.theme = "Auto".into());
                }
                cx.notify();
            }))
        };
        let head = div().relative().mb(px(16.0)).flex().items_center().gap(px(24.0)).child(kinds.mark("kinds", Shape::Line, color(colors.accent))).child(kind("Light", Some(false))).child(kind("Dark", Some(true))).child(kind("Auto", None)).child(div().flex_1())
            .child(div().text_size(px(13.0)).text_color(color(colors.muted)).child(colors.name));
        let Some(is_dark) = shown else {
            return div().child(head).child(div().text_size(px(13.0)).line_height(gpui::relative(1.5)).text_color(color(colors.muted)).child("Light by day and dark at night, as your desktop is."));
        };
        let track = Track::default();
        div().child(head).child(PALETTES.into_iter().filter(|theme| theme.dark == is_dark).fold(div().relative().child(track.mark(if is_dark { "dark paper" } else { "light paper" }, Shape::Ring, color(colors.accent))).flex().flex_wrap().gap_y(px(12.0)).mx(px(-4.0)), |row, theme| {
            let is_chosen = self.settings.theme == theme.name;
            row.child(
                div().w(px(45.0)).flex().justify_center().child(
                    div().id(theme.name).press(theme.name, colors).role(Role::RadioButton).aria_toggled(is_chosen.into()).size(px(40.0)).p(px(3.0)).rounded_full().border_2().cursor(CursorStyle::PointingHand)
                        .border_color(gpui::transparent_black()).when(is_chosen, |ring| ring.child(track.here()))
                        .when(!is_chosen, |ring| ring.hover(|ring| ring.border_color(color(colors.muted).opacity(0.35))))
                        .child(div().size_full().rounded_full().bg(color(theme.paper)).border_1().border_color(color(colors.muted).opacity(0.25)).flex().items_center().justify_center().child(div().size(px(8.0)).rounded_full().bg(color(theme.accent))))
                        .on_click(self.set(move |settings| settings.theme = theme.name.into())),
                ),
            )
        }))
    }

    pub fn accents(&self) -> Div {
        let plain = PALETTES.iter().find(|theme| theme.name == self.colors.name).copied().unwrap_or(PALETTES[0]);
        let track = Track::default();
        ACCENTS.into_iter().enumerate().fold(div().relative().child(track.mark("accent", Shape::Ring, color(self.colors.accent))).flex().flex_wrap().gap(px(2.0)).ml(px(-4.0)), |row, (index, (name, _))| {
            let is_chosen = self.settings.accent == index;
            let tone = accented(plain, index).accent;
            row.child(
                div().id(name).press(name, self.colors).role(Role::RadioButton).aria_toggled(is_chosen.into()).size(px(if self.is_large { 34.0 } else { 26.0 })).p(px(2.0)).rounded_full().border_2().cursor(CursorStyle::PointingHand)
                    .border_color(gpui::transparent_black()).when(is_chosen, |ring| ring.child(track.here()))
                    .when(!is_chosen, |ring| ring.hover(|ring| ring.border_color(color(self.colors.muted).opacity(0.4))))
                    .child(div().size_full().rounded_full().bg(color(tone)).flex().items_center().justify_center()
                        // The theme's own has a hole in it.
                        .when(index == 0, |disc| disc.child(div().size(px(if self.is_large { 10.0 } else { 7.0 })).rounded_full().bg(color(self.colors.surface)))))
                    .on_click(self.set(move |settings| settings.accent = index)),
            )
        })
    }

    pub fn glow(&self) -> Div {
        self.slider("Color from the cover", GLOWS[self.settings.glow].0.into(), self.settings.glow, GLOWS.len(), |settings, to| settings.glow = to)
    }

    pub fn warmth(&self) -> Div {
        let now = match self.settings.warmth { 0 => "Off".into(), step => format!("{step} of {WARMEST}") };
        self.slider("Warm light", now, self.settings.warmth, WARMEST + 1, |settings, to| settings.warmth = to)
    }

    pub fn crop(&self) -> Stateful<Div> {
        self.switch("Cut off white edges", self.settings.crop, |s| s.crop = !s.crop)
    }

    pub fn awake(&self) -> Stateful<Div> {
        self.switch("Keep the screen on while reading", self.settings.awake, |s| s.awake = !s.awake)
    }

    /// Every font written in itself.
    pub fn fonts(&self) -> Div {
        if !self.is_large {
            // One below the other, each written in itself.
            let (colors, track) = (self.colors, Track::default());
            return fonts::all().into_iter().fold(div().relative().child(track.mark("font", Shape::Dot, color(colors.accent))).mx(px(-12.0)), |all, Font { index, label: name, family, feel, .. }| {
                let is_chosen = self.settings.family == index;
                all.child(
                    div().id(name).press(format!("{name}, {feel}"), colors).role(Role::RadioButton).aria_toggled(is_chosen.into()).h(px(42.0)).px(px(12.0)).rounded(px(9.0)).cursor(CursorStyle::PointingHand).flex().items_center()
                        .text_color(color(if is_chosen { colors.ink } else { colors.muted })).hover(|row| row.text_color(color(colors.ink)).bg(color(colors.line).opacity(0.35)))
                        .child(div().flex_1().font_family(family).text_size(px(18.0)).child(name)).when(is_chosen, |row| row.child(div().relative().size(px(7.0)).child(track.here())))
                        .on_click(self.set(move |settings| settings.family = index)),
                )
            });
        }
        let colors = self.colors;
        let all = div().flex().flex_wrap().gap(px(10.0)).ml(px(-14.0));
        let all = fonts::all().into_iter().fold(all, |all, Font { index, label: name, family, feel, is_own }| {
            let is_chosen = self.settings.family == index;
            let feels = div().text_size(px(12.0)).text_color(color(colors.muted)).font_family(FAMILIES[1].1).child(feel);
            all.child(
                div().id(name).press(format!("{name}, {feel}"), colors).role(Role::RadioButton).aria_toggled(is_chosen.into()).rounded(px(8.0)).cursor(CursorStyle::PointingHand).font_family(family)
                    .text_color(color(if is_chosen { colors.ink } else { colors.muted }))
                    .map(|row| if is_chosen { row.bg(color(colors.surface)) } else { row.hover(|row| row.text_color(color(colors.ink)).bg(color(colors.line).opacity(0.4))) })
                    .w(px(250.0)).px(px(14.0)).py(px(10.0)).flex().items_center().gap(px(14.0))
                    .child(div().w(px(44.0)).text_size(px(30.0)).line_height(px(38.0)).child("Aa"))
                    .child(div().flex_1().min_w_0().child(div().truncate().text_size(px(17.0)).child(name)).child(feels))
                    .when(is_own, |row| {
                        let reader = self.reader.clone();
                        row.child(page::icon(format!("remove {name}"), "close", "Take this font away", false, colors).on_click(move |_, _, cx| {
                            fonts::remove(&fonts_folder(), family);
                            cx.stop_propagation();
                            reader.update(cx, |reader, cx| reader.change_all(cx, |settings| settings.lose(index)));
                        }))
                    })
                    .on_click(self.set(move |settings| settings.family = index)),
            )
        });
        let reader = self.reader.clone();
        div().child(all).child(page::choice("add font", "Add a font", Some("plus"), false, colors).mt(px(8.0)).ml(px(-12.0)).w(px(140.0)).justify_start().on_click(move |_, _, cx| reader.update(cx, |_, cx| cx.emit(PickFonts))))
    }

    pub fn sizes(&self) -> Div {
        let settings = &self.settings;
        let steps = (*SIZES.end() - *SIZES.start()) as usize + 1;
        div().flex().flex_col()
            .child(self.slider("Text size", settings.size.to_string(), (settings.size - *SIZES.start()) as usize, steps, |settings, to| settings.size = *SIZES.start() + to as u32))
            .child(self.slider("Space between lines", format!("{:.0}%", settings.line() * 100.0), settings.spacing, SPACINGS.len(), |settings, to| settings.spacing = to))
            .child(self.slider("Length of lines", format!("{:.0} letters", settings.em() * 2.3), settings.measure, MEASURES.len(), |settings, to| settings.measure = to))
    }

    /// The same in two words.
    pub fn turns(&self) -> Div {
        let track = Track::default();
        [("Pages", false), ("Scroll", true)].into_iter().fold(div().relative().child(track.mark("turns", Shape::Line, color(self.colors.accent))).flex().gap(px(24.0)), |row, (name, scrolls)| {
            row.child(page::marked_word(name, name, self.settings.scroll == scrolls, &track, self.colors).on_click(self.set(move |settings| settings.scroll = scrolls)))
        })
    }

    pub fn turning(&self) -> Div {
        let track = Track::default();
        [("Pages", "pages", false), ("Scroll", "scroll", true)].into_iter().fold(div().relative().child(track.mark("turning", Shape::Flat, color(self.colors.surface))).flex().gap(px(6.0)).ml(px(-10.0)), |row, (name, icon, scrolls)| {
            row.child(page::marked_choice(name, name, Some(icon), self.settings.scroll == scrolls, &track, self.colors).on_click(self.set(move |settings| settings.scroll = scrolls)))
        })
    }

    /// What books of text have besides.
    pub fn habits(&self) -> Div {
        let settings = &self.settings;
        div().child(self.switch("Even right edge", settings.justify, |s| s.justify = !s.justify))
            .child(self.switch("The book’s own styling", settings.book_style, |s| s.book_style = !s.book_style))
            .child(self.switch("Two pages if there is room", settings.spread, |s| s.spread = !s.spread))
    }

    pub fn print(&self) -> Stateful<Div> {
        self.switch("PDFs on the theme’s paper", self.settings.print, |s| s.print = !s.print)
    }
}

const KNOB: f32 = 16.0;

/// What a group of these is called.
pub fn heading(text: impl Into<SharedString>, colors: Palette) -> Div {
    div().mt(px(22.0)).mb(px(9.0)).text_size(px(12.0)).text_color(color(colors.muted)).child(text.into())
}
