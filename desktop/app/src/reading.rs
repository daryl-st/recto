//! The Reading page: today, the year as the edge of a book with a leaf for
//! every day, the books finished, and goals for those who want them.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::mpsc::Sender;

use gpui::{
    Role, ScrollHandle, 
    Bounds, Context, CursorStyle, Entity, EventEmitter, FocusHandle, KeyDownEvent, MouseButton, MouseMoveEvent, Pixels, Render, SharedString,
    Stateful, Window, canvas, div, fill, point, prelude::*, px, relative, size,
};
use jiff::ToSpan;
use jiff::civil::Date;

use crate::dates::{duration, number, of, spoken};
use crate::diary::Diary;
use crate::home::Home;
use crate::bar::{frame, left, top};
use crate::keys::{Command, Group};
use crate::librarian::Errand;
use crate::reader::Reader;
use crate::settings::{FAMILIES, Goals};
use crate::press::{Button, scroller};
use crate::theme::{Palette, color, palette};

/// Height of the longest day.
const EDGE: f32 = 132.0;
/// Below the days, where finished books are marked.
const MARKS: f32 = 14.0;
/// Covers shown at most.
const COVERS: usize = 60;

pub enum Leaf {
    Open(i64),
    Leave,
}

pub struct Reading {
    pub focus: FocusHandle,
    reader: Entity<Reader>,
    home: Entity<Home>,
    errands: Sender<Errand>,
    diary: Option<Box<Diary>>,
    sets_goals: bool,
    scroll: ScrollHandle,
    /// The day under the pointer.
    over: Option<Date>,
    edge: Rc<Cell<Bounds<Pixels>>>,
}

impl EventEmitter<Leaf> for Reading {}

impl Reading {
    pub fn new(reader: Entity<Reader>, home: Entity<Home>, errands: Sender<Errand>, cx: &mut Context<Self>) -> Self {
        // Covers come to the desk.
        cx.observe(&home, |_, _, cx| cx.notify()).detach();
        Self { focus: cx.focus_handle(), reader, home, errands, diary: None, sets_goals: false, over: None, edge: Rc::default(), scroll: ScrollHandle::new() }
    }

    pub fn come(&mut self, cx: &mut Context<Self>) {
        self.sets_goals = false;
        self.over = None;
        self.ask(crate::dates::today().year());
        cx.notify();
    }

    /// Reads the shown year again, after something changed.
    pub fn refresh(&self) {
        self.ask(self.diary.as_ref().map_or_else(|| crate::dates::today().year(), |diary| diary.year));
    }

    fn ask(&self, year: i16) {
        _ = self.errands.send(Errand::Diary(year));
    }

    pub fn know(&mut self, diary: Box<Diary>, cx: &mut Context<Self>) {
        self.diary = Some(diary);
        cx.notify();
    }

    fn turn_year(&mut self, by: i16, cx: &mut Context<Self>) {
        let Some(diary) = &self.diary else { return };
        let year = diary.year + by;
        if year <= diary.today.year() && year >= 1970 {
            self.over = None;
            self.ask(year);
            cx.notify();
        }
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let command = self.reader.read(cx).settings.keys.command(Group::Pages, &event.keystroke);
        match (event.keystroke.key.as_str(), command) {
            ("escape", _) if self.sets_goals => self.sets_goals = false,
            ("escape", _) | (_, Some(Command::Leave)) => cx.emit(Leaf::Leave),
            (_, Some(Command::Goals)) => self.sets_goals = !self.sets_goals,
            (_, Some(Command::YearBefore)) => self.turn_year(-1, cx),
            (_, Some(Command::YearAfter)) => self.turn_year(1, cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn moved(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(diary) = &self.diary else { return };
        let edge = self.edge.get();
        let days = days_in(diary.year);
        let over = edge.contains(&event.position).then(|| {
            let part = (event.position.x - edge.origin.x) / edge.size.width;
            first_day(diary.year).saturating_add(((part * days as f32) as i64).clamp(0, days - 1).days())
        });
        let over = over.filter(|day| *day <= diary.today);
        if self.over != over {
            self.over = over;
            cx.notify();
        }
    }

    // Drawing.

    /// Today in a sentence, and what it is part of.
    fn today(&self, diary: &Diary, goals: Goals, colors: Palette, is_narrow: bool) -> gpui::Div {
        let seconds = diary.seconds_today();
        let goal = i64::from(goals.day_minutes) * 60;
        let sentence = match (seconds >= 60, goal > 0) {
            (false, false) => "Nothing read yet today.".to_owned(),
            (false, true) => format!("Nothing read yet today, of {}.", spoken(goal)),
            (true, true) if seconds >= goal => format!("{} read today. That was the goal.", spoken(seconds)),
            (true, true) => format!("{} read today, of {}.", spoken(seconds), spoken(goal)),
            (true, false) => format!("{} read today.", spoken(seconds)),
        };
        let run = diary.run();
        let days = |n: i64| if n == 1 { "One day".to_owned() } else { format!("{n} days") };
        let run = match run.days {
            0 => None,
            n if !run.has_today => Some(format!("{} in a row until yesterday.", days(n))),
            n if n > 1 && n >= run.longest => Some(format!("{} in a row, the longest this year.", days(n))),
            n if n > 1 => Some(format!("{} in a row. The longest this year was {}.", days(n), run.longest)),
            _ => None,
        };
        let (week, before) = diary.weeks();
        let week = (week >= 60).then(|| {
            let change = week - before;
            let than = match change {
                _ if before < 60 => String::new(),
                -300..=300 => ", about as in the week before".to_owned(),
                301.. => format!(", {} more than in the week before", duration(change)),
                _ => format!(", {} less than in the week before", duration(-change)),
            };
            format!("{} in the last seven days{than}.", duration(week))
        });
        let more = [run, week].into_iter().flatten().collect::<Vec<_>>().join(" ");
        let more = if more.is_empty() { "What you read here is counted while the book is in front of you, and stays on this computer.".to_owned() } else { more };
        div()
            .child(div().font_family(FAMILIES[0].1).text_size(px(if is_narrow { 27.0 } else { 38.0 })).line_height(relative(1.2)).child(sentence))
            .child(div().mt(px(12.0)).max_w(px(640.0)).text_size(px(15.0)).line_height(relative(1.5)).text_color(color(colors.muted)).child(more))
    }

    fn year(&self, diary: &Diary, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let arrow = |id: &'static str, sign: &'static str, by: i16, works: bool| {
            div().id(id).when(works, |arrow| arrow.press(if by < 0 { "Year before" } else { "Year after" }, colors)).size(px(36.0)).rounded(px(8.0)).flex().items_center().justify_center().text_size(px(20.0)).text_color(color(colors.muted))
                .when(!works, |arrow| arrow.opacity(0.25))
                .when(works, |arrow| arrow.cursor(CursorStyle::PointingHand).hover(|arrow| arrow.text_color(color(colors.ink))))
                .child(sign).on_click(cx.listener(move |this, _, _, cx| this.turn_year(by, cx)))
        };
        let seconds = |day: Date| diary.shown.days.iter().find(|(on, _)| *on == number(day)).map_or(0, |(_, seconds)| *seconds);
        let said = match self.over {
            Some(day) => {
                let time = seconds(day);
                let books: Vec<String> = diary.shown.finished.iter().filter(|book| of(book.finished_at) == day).map(|book| format!("finished {}", book.title)).collect();
                let read = if time >= 30 { duration(time) } else { "nothing read".to_owned() };
                [day.strftime("%A, %-d %B").to_string(), read].into_iter().chain(books).collect::<Vec<_>>().join(" · ")
            }
            None if diary.shown.totals.seconds < 30 => "Nothing read here in this year.".to_owned(),
            None => format!("{} on {}", duration(diary.shown.totals.seconds), count(diary.shown.totals.days, "day")),
        };
        let first = first_day(diary.year);
        let (days, from) = (days_in(diary.year), number(first));
        let most = diary.shown.days.iter().map(|(_, seconds)| *seconds).max().unwrap_or(0).max(1800) as f32;
        let mut leaves = vec![0.0f32; days as usize];
        for (day, seconds) in &diary.shown.days {
            if let Some(leaf) = leaves.get_mut((day - from) as usize) {
                *leaf = *seconds as f32 / most;
            }
        }
        let finished: Vec<i64> = diary.shown.finished.iter().map(|book| number(of(book.finished_at)) - from).collect();
        let today = number(diary.today) - from;
        let over = self.over.map(|day| number(day) - from);
        let edge = self.edge.clone();
        let drawing = canvas(move |bounds, _, _| edge.set(bounds), move |bounds: Bounds<Pixels>, _, window, _| {
            let step = f32::from(bounds.size.width) / leaves.len() as f32;
            let scale = window.scale_factor();
            // Whole pixels, so that every leaf is as sharp as the next.
            let snap = |x: f32| (x * scale).round() / scale;
            let wide = (step * 0.62 * scale).floor().max(1.0) / scale;
            for (index, &part) in leaves.iter().enumerate() {
                let day = index as i64;
                let tall = if part > 0.0 { (part.min(1.0) * EDGE).max(5.0) } else { 2.0 };
                let tone = match part > 0.0 {
                    _ if Some(day) == over => color(colors.ink),
                    true if day == today => color(colors.accent),
                    true => color(colors.accent).opacity(0.62),
                    false if day > today => color(colors.line).opacity(0.5),
                    false => color(colors.line),
                };
                let at = point(bounds.origin.x + px(snap(index as f32 * step)), bounds.origin.y + px(EDGE - tall));
                window.paint_quad(fill(Bounds::new(at, size(px(wide), px(tall))), tone));
            }
            for &day in &finished {
                let middle = (day as f32 + 0.31) * step;
                let at = point(bounds.origin.x + px(snap(middle - 2.5)), bounds.origin.y + px(EDGE + 6.0));
                window.paint_quad(fill(Bounds::new(at, size(px(5.0), px(5.0))), color(colors.ink)).corner_radii(px(2.5)));
            }
        });
        let mut months = div().relative().h(px(20.0)).mt(px(4.0));
        for month in 1..=12 {
            let Ok(start) = Date::new(diary.year, month, 1) else { continue };
            let is_now = start == diary.today.first_of_month();
            months = months.child(
                div().absolute().left(relative((number(start) - from) as f32 / days as f32)).w(relative(1.0 / 12.0)).overflow_hidden()
                    .text_size(px(12.0)).text_color(color(if is_now { colors.ink } else { colors.muted })).child(start.strftime("%b").to_string()),
            );
        }
        div()
            .child(
                div().flex().flex_wrap().items_center().gap_x(px(4.0)).mb(px(18.0))
                    .child(div().ml(px(-10.0)).child(arrow("year before", "‹", -1, true)))
                    .child(div().font_family(FAMILIES[0].1).text_size(px(22.0)).child(diary.year.to_string()))
                    .child(arrow("year after", "›", 1, diary.year < diary.today.year()))
                    .child(div().ml(px(8.0)).text_size(px(14.0)).text_color(color(if self.over.is_some() { colors.ink } else { colors.muted })).child(said)),
            )
            .child(div().w_full().h(px(EDGE + MARKS)).child(drawing.size_full()))
            .child(months)
    }

    fn books(&mut self, colors: Palette, goals: Goals, scale: f32, cx: &mut Context<Self>) -> gpui::Div {
        let Some(diary) = &self.diary else { return div() };
        let is_now = diary.year == diary.today.year();
        let done = diary.shown.finished.len();
        let words = if done == 0 { "No books finished".to_owned() } else { format!("{} finished", count(done as i64, "book")) };
        let pace = (is_now && goals.year_books > 0).then(|| {
            let (goal, ahead) = (goals.year_books, diary.ahead(goals.year_books));
            match ahead {
                _ if done >= goal as usize => format!("The goal of {goal} is reached"),
                0.5.. => format!("Of {goal}, ahead of pace"),
                -0.5..0.5 => format!("Of {goal}, on pace"),
                _ => format!("Of {goal}, {} behind pace", (-ahead).ceil()),
            }
        });
        let finished: Vec<(i64, String, i64)> = diary.shown.finished.iter().rev().take(COVERS).map(|book| (book.id, book.title.clone(), book.seconds)).collect();
        let mut covers = div().flex().flex_wrap().gap(px(18.0));
        for (id, title, seconds) in finished {
            let cover = self.home.update(cx, |home, _| home.cover_of(id, &title, 84.0, colors, scale));
            covers = covers.child(
                div().id(("finished", id as u64)).press(title, colors).w(px(84.0)).cursor(CursorStyle::PointingHand).child(cover)
                    .child(div().mt(px(6.0)).text_size(px(12.0)).text_color(color(colors.muted)).child(if seconds >= 60 { duration(seconds) } else { " ".into() }))
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(Leaf::Open(id)))),
            );
        }
        div().child(heading(words, colors))
            .children(pace.map(|pace| div().mt(px(-8.0)).mb(px(16.0)).text_size(px(13.0)).text_color(color(colors.muted)).child(pace)))
            .child(covers)
    }

    /// Where most of the year's reading went.
    fn most(&self, diary: &Diary, colors: Palette, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let most = diary.shown.books.first().filter(|book| book.seconds >= 60)?.seconds as f32;
        let mut rows = div();
        for book in diary.shown.books.iter().filter(|book| book.seconds >= 60).take(7) {
            let id = book.id;
            rows = rows.child(
                div().id(("read", id as u64)).press(format!("{}, {}", book.title, duration(book.seconds)), colors).py(px(8.0)).cursor(CursorStyle::PointingHand)
                    .child(
                        div().flex().items_baseline().gap(px(14.0))
                            .child(div().flex_1().min_w_0().truncate().font_family(FAMILIES[0].1).text_size(px(15.0)).child(book.title.clone()))
                            .child(div().flex_none().text_size(px(13.0)).text_color(color(colors.muted)).child(duration(book.seconds))),
                    )
                    .child(div().mt(px(6.0)).h(px(2.0)).w(relative(book.seconds as f32 / most)).bg(color(colors.accent).opacity(0.62)))
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(Leaf::Open(id)))),
            );
        }
        Some(div().child(heading("Read the most".into(), colors)).child(rows))
    }

    fn pace(&self, diary: &Diary, colors: Palette) -> Option<gpui::Div> {
        let (speed, change) = diary.speed()?;
        let unit = if speed.is_words { "words" } else { "characters" };
        // As long as many novels are.
        let novel = if speed.is_words { 90_000 } else { 200_000 } * 60 / speed.a_minute.max(1);
        let than = match change {
            None => String::new(),
            Some(-9..=9) => " That is as fast as the month before.".to_owned(),
            Some(change) if change > 0 => format!(" That is {change} more than the month before."),
            Some(change) => format!(" That is {} fewer than the month before.", -change),
        };
        Some(div().child(heading(format!("{} {unit} a minute", speed.a_minute), colors)).child(
            div().text_size(px(14.0)).line_height(relative(1.5)).text_color(color(colors.muted)).child(format!("At your pace a novel takes about {}.{than}", duration(novel))),
        ))
    }

    /// The goals that are set, as lines that fill. The one for today and the
    /// one for the year are told where those are.
    fn progress(&self, diary: &Diary, goals: Goals, colors: Palette) -> Option<gpui::Div> {
        let week = i64::from(goals.week_minutes) * 60;
        let mut lines = Vec::new();
        if goals.day_minutes > 0 {
            lines.push(("Today", diary.seconds_today(), i64::from(goals.day_minutes) * 60, true));
        }
        if week > 0 {
            lines.push(("This week", diary.seconds_this_week(), week, true));
        }
        if goals.month_books > 0 {
            lines.push(("Books this month", diary.finished_this_month() as i64, goals.month_books.into(), false));
        }
        if goals.year_books > 0 {
            lines.push(("Books this year", diary.finished_this_year() as i64, goals.year_books.into(), false));
        }
        if lines.is_empty() {
            return None;
        }
        let mut rows = div().flex().flex_wrap().gap_x(px(40.0)).gap_y(px(20.0));
        for (name, done, goal, is_time) in lines {
            let say = |amount: i64| if is_time { duration(amount) } else { amount.to_string() };
            rows = rows.child(
                div().flex_1().min_w(px(150.0)).text_size(px(13.0))
                    .child(div().flex().gap(px(10.0)).child(div().flex_1().child(name)).child(div().text_color(color(colors.muted)).child(format!("{} of {}", say(done), say(goal)))))
                    .child(div().mt(px(8.0)).h(px(3.0)).rounded(px(1.5)).bg(color(colors.line))
                        .child(div().h_full().rounded(px(1.5)).bg(color(colors.accent)).w(relative((done as f32 / goal as f32).clamp(0.0, 1.0))))),
            );
        }
        Some(rows)
    }

    fn goals(&self, goals: Goals, colors: Palette, cx: &mut Context<Self>) -> gpui::Div {
        let time = |minutes: u32| duration(i64::from(minutes) * 60);
                let rows: [GoalRow; 4] = [
            ("Each day", time(goals.day_minutes), goals.day_minutes > 0, |goals, by| goals.day_minutes = step(goals.day_minutes, by * 5, 1_440)),
            ("Each week", time(goals.week_minutes), goals.week_minutes > 0, |goals, by| goals.week_minutes = step(goals.week_minutes, by * 30, 10_080)),
            ("Books each month", goals.month_books.to_string(), goals.month_books > 0, |goals, by| goals.month_books = step(goals.month_books, by, 1_000)),
            ("Books each year", goals.year_books.to_string(), goals.year_books > 0, |goals, by| goals.year_books = step(goals.year_books, by, 10_000)),
        ];
        let button = |id: SharedString, sign: &'static str| {
            div().id(id.clone()).press(id, colors).size(px(40.0)).rounded(px(8.0)).flex().items_center().justify_center().text_size(px(18.0)).cursor(CursorStyle::PointingHand)
                .hover(|button| button.bg(color(colors.line).opacity(0.55))).child(sign)
        };
        let mut all = div().flex().flex_wrap().gap_x(px(48.0));
        for (name, value, is_set, change) in rows {
            let changing = |by: i32| {
                cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _, cx| {
                    this.reader.update(cx, |reader, cx| reader.change(cx, |settings| change(&mut settings.goals, by)));
                    cx.notify();
                })
            };
            all = all.child(
                div().w(px(330.0)).max_w_full().h(px(48.0)).flex().items_center().text_size(px(15.0))
                    .child(div().flex_1().child(name))
                    .child(button(format!("{name} less").into(), "−").on_click(changing(-1)))
                    .child(div().w(px(92.0)).text_center().text_color(color(if is_set { colors.ink } else { colors.muted })).child(if is_set { value } else { "no goal".into() }))
                    .child(button(format!("{name} more").into(), "+").on_click(changing(1))),
            );
        }
        all
    }
}

/// Its name, how much it is, whether it is set, and what a step does.
type GoalRow = (&'static str, String, bool, fn(&mut Goals, i32));

fn step(value: u32, by: i32, most: u32) -> u32 {
    value.saturating_add_signed(by).min(most)
}

fn heading(text: String, colors: Palette) -> gpui::Div {
    div().mb(px(16.0)).font_family(FAMILIES[0].1).text_size(px(20.0)).text_color(color(colors.ink)).child(text)
}

fn count(n: i64, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

fn first_day(year: i16) -> Date {
    Date::new(year, 1, 1).unwrap_or(Date::constant(1970, 1, 1))
}

fn days_in(year: i16) -> i64 {
    first_day(year).days_in_year().into()
}

impl Render for Reading {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = &self.reader.read(cx).settings;
        let (colors, goals) = (palette(&settings.theme, window.appearance()), settings.goals);
        let frame = frame(window);
        let width = f32::from(window.viewport_size().width) - frame - left(window);
        let content = (width - 2.0 * (width * 0.07).clamp(20.0, 96.0)).clamp(200.0, 1080.0).floor();
        let is_narrow = content < 720.0;
        let word = |id: &'static str, is_chosen: bool| -> Stateful<gpui::Div> {
            div().id(id).press(id, colors).px(px(6.0)).mx(px(-6.0)).h(px(36.0)).flex().items_center().text_size(px(14.0)).cursor(CursorStyle::PointingHand)
                .text_color(color(if is_chosen { colors.ink } else { colors.muted })).hover(|word| word.text_color(color(colors.ink)))
                .child(div().pb(px(3.0)).border_b_1().border_color(if is_chosen { color(colors.accent) } else { gpui::transparent_black() }).child(id))
        };
        let head = div().flex().justify_end().gap(px(24.0))
            .child(word("Goals", self.sets_goals).on_click(cx.listener(|this, _, _, cx| {
                this.sets_goals = !this.sets_goals;
                cx.notify();
            })))
            .child(word("All books", false).on_click(cx.listener(|_, _, _, cx| cx.emit(Leaf::Leave))));
        let mut page = div().w(px(content)).pt(px(34.0)).pb(px(64.0)).child(head);
        if self.diary.is_some() {
            let books = self.books(colors, goals, window.scale_factor(), cx);
            if let Some(diary) = &self.diary {
                let aside: Vec<gpui::Div> = [self.most(diary, colors, cx), self.pace(diary, colors)].into_iter().flatten().collect();
                let rule = || div().h(px(1.0)).bg(color(colors.line));
                page = page.child(self.today(diary, goals, colors, is_narrow).mt(px(18.0)))
                    .children(self.progress(diary, goals, colors).map(|goals| goals.mt(px(30.0))))
                    .when(self.sets_goals, |page| page.child(div().mt(px(26.0)).child(rule()).child(self.goals(goals, colors, cx).py(px(14.0))).child(rule())))
                    .child(self.year(diary, colors, cx).mt(px(52.0)))
                    .child(
                        div().mt(px(48.0)).flex().gap(px(if is_narrow { 44.0 } else { 72.0 })).when(is_narrow, |below| below.flex_col())
                            .child(books.map(|books| if is_narrow { books } else { books.flex_1().min_w_0() }))
                            .when(!aside.is_empty(), |below| {
                                below.child(div().flex().flex_col().gap(px(44.0)).map(|side| if is_narrow { side } else { side.w(relative(0.36)).flex_none() }).children(aside))
                            }),
                    );
            }
        }
        div().size_full().p(px(frame)).pl(px(left(window))).pt(px(top(window))).track_focus(&self.focus).id("reading-page").role(Role::Group).aria_label("Reading").on_key_down(cx.listener(Self::key)).on_mouse_move(cx.listener(Self::moved)).child(
            scroller("reading", &self.scroll).size_full().bg(color(colors.paper))
                .when(frame > 0.0, |sheet| sheet.rounded(px(10.0)).shadow_sm())
                .on_mouse_down(MouseButton::Navigate(gpui::NavigationDirection::Back), cx.listener(|_, _, _, cx| cx.emit(Leaf::Leave)))
                .child(div().w_full().flex().justify_center().child(page)),
        )
    }
}
