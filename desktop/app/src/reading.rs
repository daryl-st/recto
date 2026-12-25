//! The Reading page: today and this week, every day of the year, when reading
//! happens, the books it went to, and goals for those who want them.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;
use std::sync::mpsc::Sender;

use gpui::{
    Role, ScrollHandle, 
    Bounds, Context, CursorStyle, Entity, EventEmitter, FocusHandle, KeyDownEvent, MouseButton, MouseMoveEvent, Pixels, Render, SharedString, Stateful,
    Window, canvas, div, fill, point, prelude::*, px, relative, size,
};
use jiff::ToSpan;
use jiff::civil::Date;

use crate::dates::{duration, number, of, spoken};
use crate::diary::Diary;
use crate::home::{Home, shown_title};
use crate::bar::{frame, left, top};
use crate::motion::Glide;
use crate::page;
use crate::keys::{Command, Group};
use crate::librarian::Errand;
use crate::reader::Reader;
use crate::settings::{FAMILIES, Goals};
use crate::press::{Button, scroller};
use crate::theme::{Palette, color, palette};

/// A year touches this many weeks at most, each of them a column.
const WEEKS: f32 = 54.0;
/// Height of the longest day of this week.
const WEEK: f32 = 112.0;
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MONTHS: [&str; 12] = ["J", "F", "M", "A", "M", "J", "J", "A", "S", "O", "N", "D"];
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
    /// The card for that, on its way in or out.
    card: Glide,
    scroll: ScrollHandle,
    /// The day under the pointer.
    over: Option<Date>,
    edge: Rc<Cell<Bounds<Pixels>>>,
    /// How high the days of the year are.
    tall: f32,
}

impl EventEmitter<Leaf> for Reading {}

impl Reading {
    pub fn new(reader: Entity<Reader>, home: Entity<Home>, errands: Sender<Errand>, cx: &mut Context<Self>) -> Self {
        // Covers come to the desk.
        cx.observe(&home, |_, _, cx| cx.notify()).detach();
        Self { focus: cx.focus_handle(), reader, home, errands, diary: None, sets_goals: false, card: Glide::still(0.0), over: None, edge: Rc::default(), tall: 0.0, scroll: ScrollHandle::new() }
    }

    pub fn come(&mut self, cx: &mut Context<Self>) {
        (self.sets_goals, self.card) = (false, Glide::still(0.0));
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

    /// Has the year that is shown told like a story, or one of its months.
    fn look_back(&self, month: Option<i8>) {
        if let Some(diary) = &self.diary {
            _ = self.errands.send(Errand::Facts(diary.year, month));
        }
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
            (_, Some(Command::LookBack)) => self.look_back(None),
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
            let step = edge.size.width / WEEKS;
            let (week, row) = ((event.position.x - edge.origin.x) / step, (event.position.y - edge.origin.y) / step);
            week as i64 * 7 + (row as i64).min(6) - before_first(diary.year)
        });
        let over = over.filter(|day| (0..days).contains(day)).map(|day| first_day(diary.year).saturating_add(day.days()));
        let over = over.filter(|day| *day <= diary.today);
        if self.over != over {
            self.over = over;
            cx.notify();
        }
    }

    // Drawing.

    /// How long it was today, and what that is part of.
    fn today(&self, diary: &Diary, goals: Goals, colors: Palette, is_narrow: bool) -> gpui::Div {
        let seconds = diary.seconds_today();
        let goal = i64::from(goals.day_minutes) * 60;
        let figure = if seconds >= 60 { duration(seconds) } else { "Not yet".to_owned() };
        let under = match goal {
            0 => "read today".to_owned(),
            _ if seconds >= goal => "read today, and that was the goal".to_owned(),
            _ => format!("read today, of {}", spoken(goal)),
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
            .child(div().ml(px(-3.0)).font_family(FAMILIES[0].1).text_size(px(if is_narrow { 46.0 } else { 76.0 })).line_height(relative(1.1)).child(figure))
            .child(div().font_family(FAMILIES[0].1).text_size(px(20.0)).child(under))
            .child(div().mt(px(14.0)).max_w(px(440.0)).text_size(px(14.0)).line_height(relative(1.55)).text_color(color(colors.muted)).child(more))
    }

    /// This week, with the goal as a line across it.
    fn week(&self, diary: &Diary, goals: Goals, colors: Palette) -> gpui::Div {
        let (days, today) = (diary.week(), usize::from(diary.today.weekday().to_monday_zero_offset() as u8));
        let goal = i64::from(goals.day_minutes) * 60;
        let most = days.into_iter().max().unwrap_or(0).max(goal * 5 / 4).max(1800);
        let line = (goal > 0).then(|| {
            let up = goal as f32 / most as f32 * WEEK;
            div().absolute().left_0().right_0().bottom(px(26.0 + up)).h(px(1.0)).bg(color(colors.muted).opacity(0.45))
        });
        let bars = days.into_iter().enumerate().map(|(day, seconds)| Bar { name: WEEKDAYS[day], seconds, is_now: day == today, is_ahead: day > today }).collect::<Vec<_>>();
        div().relative().children(line).child(bars_of(&bars, most, WEEK, colors))
    }

    /// The year in a few large figures.
    fn figures(&self, diary: &Diary, colors: Palette, is_narrow: bool) -> gpui::Div {
        let shown = &diary.shown;
        let figure = |figure: String, name: &str| {
            div().child(div().font_family(FAMILIES[0].1).text_size(px(if is_narrow { 28.0 } else { 40.0 })).line_height(relative(1.15)).child(figure))
                .child(div().text_size(px(13.0)).text_color(color(colors.muted)).child(name.to_owned()))
        };
        let many = |n: i64, one: &'static str, more: &'static str| if n == 1 { one } else { more };
        let (hours, days, books, marks) = (shown.totals.seconds / 3600, shown.totals.days, shown.finished.len() as i64, shown.highlights);
        let time = if hours > 0 { figure(hours.to_string(), many(hours, "hour read", "hours read")) } else { figure((shown.totals.seconds / 60).to_string(), "minutes read") };
        div().flex().flex_wrap().gap_x(px(if is_narrow { 32.0 } else { 64.0 })).gap_y(px(18.0)).child(time)
            .child(figure(days.to_string(), many(days, "day with a book", "days with a book")))
            .child(figure(books.to_string(), many(books, "book finished", "books finished")))
            .child(figure(marks.to_string(), many(marks, "passage marked", "passages marked")))
    }

    fn year(&self, diary: &Diary, colors: Palette, is_narrow: bool, cx: &mut Context<Self>) -> gpui::Div {
        let turn = |id: &'static str, sign: &'static str, by: i16, works: bool| {
            div().id(id).when(works, |arrow| arrow.press(if by < 0 { "Year before" } else { "Year after" }, colors)).size(px(34.0)).rounded(px(8.0)).flex().items_center().justify_center().text_size(px(20.0)).text_color(color(colors.muted))
                .when(!works, |arrow| arrow.opacity(0.25))
                .when(works, |arrow| arrow.cursor(CursorStyle::PointingHand).hover(|arrow| arrow.text_color(color(colors.ink)).bg(color(colors.line).opacity(0.45))))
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
            None => "Every square is a day, a dot a book finished. Click a month to look back on it.".to_owned(),
        };
        let first = first_day(diary.year);
        let (days, from, offset) = (days_in(diary.year), number(first), before_first(diary.year));
        let mut read = vec![0; days as usize];
        for (day, seconds) in &diary.shown.days {
            if let Some(square) = read.get_mut((day - from) as usize) {
                *square = *seconds;
            }
        }
        let finished: Vec<i64> = diary.shown.finished.iter().map(|book| number(of(book.finished_at)) - from).collect();
        let (today, over) = (number(diary.today) - from, self.over.map(|day| number(day) - from));
        let edge = self.edge.clone();
        let drawing = canvas(move |bounds, _, _| edge.set(bounds), move |bounds: Bounds<Pixels>, _, window, _| {
            let step = f32::from(bounds.size.width) / WEEKS;
            let cell = step - (step * 0.18).clamp(1.0, 4.0);
            for (index, &seconds) in read.iter().enumerate() {
                let day = index as i64;
                let (week, row) = ((day + offset) / 7, (day + offset) % 7);
                let square = Bounds::new(bounds.origin + point(px(week as f32 * step), px(row as f32 * step)), size(px(cell), px(cell)));
                let tone = match seconds / 60 {
                    _ if day > today => color(colors.line).opacity(0.3),
                    0 => color(colors.line).opacity(0.75),
                    1..15 => color(colors.accent).opacity(0.32),
                    15..30 => color(colors.accent).opacity(0.52),
                    30..60 => color(colors.accent).opacity(0.75),
                    _ => color(colors.accent),
                };
                let round = px((cell * 0.22).min(4.0));
                window.paint_quad(fill(square, tone).corner_radii(round));
                if Some(day) == over || day == today {
                    window.paint_quad(gpui::quad(square, round, gpui::transparent_black(), px(1.5), color(colors.ink), Default::default()));
                }
                if finished.contains(&day) {
                    let across = px((cell * 0.4).max(3.0));
                    let on = if seconds >= 1800 { colors.on_accent } else { colors.ink };
                    window.paint_quad(fill(Bounds::centered_at(square.center(), size(across, across)), color(on)).corner_radii(across / 2.0));
                }
            }
        });
        let mut months = div().relative().h(px(22.0));
        for month in 1..=12 {
            let Ok(start) = Date::new(diary.year, month, 1) else { continue };
            let is_now = start == diary.today.first_of_month();
            let week = (number(start) - from + offset + 6) / 7;
            let name = start.strftime("%B").to_string();
            // A month with reading can be looked back on.
            let after = number(start.saturating_add(1.month()));
            let has_any = diary.shown.days.iter().any(|(day, seconds)| (number(start)..after).contains(day) && *seconds >= 60);
            months = months.child(
                div().id(("month", month as usize)).absolute().left(relative(week as f32 / WEEKS)).text_size(px(12.0)).text_color(color(if is_now { colors.ink } else { colors.muted }))
                    .when(has_any, |name_of| name_of.press(format!("Look back on {name}"), colors).cursor(CursorStyle::PointingHand).hover(|name| name.text_color(color(colors.accent)))
                        .tooltip(page::tip(format!("Look back on {name}"), colors)).on_click(cx.listener(move |this, _, _, _| this.look_back(Some(month)))))
                    .child(start.strftime(if is_narrow { "%b" } else { "%B" }).to_string().chars().take(if is_narrow { 1 } else { 9 }).collect::<String>()),
            );
        }
        div()
            .child(
                div().flex().items_start().gap(px(24.0)).child(self.figures(diary, colors, is_narrow).flex_1())
                    .child(div().flex_none().flex().items_center().child(turn("year before", "‹", -1, true)).child(div().px(px(4.0)).font_family(FAMILIES[0].1).text_size(px(20.0)).child(diary.year.to_string())).child(turn("year after", "›", 1, diary.year < diary.today.year()))),
            )
            .child(months.mt(px(38.0)))
            // As high as seven of its squares, however wide it is.
            .child(div().w_full().h(px(self.tall)).child(drawing.size_full()))
            .child(div().mt(px(10.0)).flex().items_center().gap(px(16.0)).child(div().flex_1().min_w_0().h(px(20.0)).text_size(px(13.0)).text_color(color(if self.over.is_some() { colors.ink } else { colors.muted })).truncate().child(said))
                .when(diary.shown.totals.seconds >= 60, |row| row.child(
                    div().id("look back").press(format!("Look back on {}", diary.year), colors).flex_none().h(px(36.0)).px(px(14.0)).flex().items_center().rounded(px(8.0)).cursor(CursorStyle::PointingHand).text_size(px(14.0))
                        .bg(color(colors.accent)).text_color(color(colors.on_accent)).child(format!("Look back on {}", diary.year)).on_click(cx.listener(|this, _, _, _| this.look_back(None))))))
    }

    /// When in the year, and when in the week.
    fn habits(&self, diary: &Diary, colors: Palette, is_narrow: bool) -> Option<gpui::Div> {
        let (months, weekdays) = diary.shares();
        let (most_month, most_day) = (months.into_iter().max()?, weekdays.into_iter().max()?);
        if most_day < 60 {
            return None;
        }
        let is_this = diary.year == diary.today.year();
        let now = diary.today.month() as usize - 1;
        let year = months.into_iter().enumerate().map(|(month, seconds)| Bar { name: MONTHS[month], seconds, is_now: is_this && month == now, is_ahead: is_this && month > now }).collect::<Vec<_>>();
        let best = |all: &[i64], most: i64| all.iter().position(|seconds| *seconds == most).unwrap_or(0);
        let (month, day) = (best(&months, most_month), best(&weekdays, most_day));
        let week = weekdays.into_iter().enumerate().map(|(at, seconds)| Bar { name: WEEKDAYS[at], seconds, is_now: at == day, is_ahead: false }).collect::<Vec<_>>();
        let side = |title: String, bars: &[Bar], most: i64| div().child(heading(title, colors)).child(bars_of(bars, most, 120.0, colors));
        let name = first_day(diary.year).saturating_add((month as i64).months()).strftime("%B").to_string();
        let year = side(format!("Most of it in {name}"), &year, most_month);
        let week = side(format!("Mostly on {}s", DAYS[day]), &week, most_day);
        Some(div().flex().gap(px(if is_narrow { 40.0 } else { 72.0 })).map(|both| if is_narrow { both.flex_col().child(year).child(week) } else { both.child(year.flex_1().min_w_0()).child(week.w(relative(0.36)).flex_none()) }))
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
        let mut covers = div().flex().flex_wrap().gap(px(22.0));
        for (id, title, seconds) in finished {
            let cover = self.home.update(cx, |home, _| home.cover_of(id, &title, 104.0, colors, scale));
            covers = covers.child(
                div().id(("finished", id as u64)).press(title, colors).w(px(104.0)).cursor(CursorStyle::PointingHand).child(cover)
                    .child(div().mt(px(6.0)).text_size(px(12.0)).text_color(color(colors.muted)).child(if seconds >= 60 { duration(seconds) } else { " ".into() }))
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(Leaf::Open(id)))),
            );
        }
        div().child(heading(words, colors))
            .children(pace.map(|pace| div().mt(px(-8.0)).mb(px(16.0)).text_size(px(13.0)).text_color(color(colors.muted)).child(pace)))
            .child(covers)
    }

    /// Where most of the year's reading went.
    /// The books that took the most time, as they stand on a shelf: the longer
    /// one was read, the larger it is.
    fn most(&self, diary: &Diary, content: f32, colors: Palette, scale: f32, cx: &mut Context<Self>) -> Option<gpui::Div> {
        const GAP: f32 = 32.0;
        let read: Vec<_> = diary.shown.books.iter().filter(|book| book.seconds >= 60).take(((content + GAP) / 180.0).clamp(2.0, 6.0) as usize).collect();
        let most = read.first()?.seconds as f32;
        let wide = (content - GAP * (read.len() as f32 - 1.0)) / read.len() as f32;
        let mut shelf = div().flex().items_end().gap(px(GAP));
        for book in read {
            let (id, title) = (book.id, shown_title(&book.title));
            // By its surface, not its height, or the first would dwarf the rest.
            let width = (168.0 * (book.seconds as f32 / most).sqrt()).max(64.0).min(wide);
            let cover = self.home.update(cx, |home, _| home.cover_of(id, &title, width, colors, scale));
            let shows: SharedString = format!("read {id}").into();
            shelf = shelf.child(
                div().id(("read", id as u64)).group(shows.clone()).press(format!("{title}, {}", duration(book.seconds)), colors).w(px(width.max(112.0).min(wide))).flex_none().cursor(CursorStyle::PointingHand)
                    .child(div().flex().child(cover))
                    .child(div().mt(px(14.0)).font_family(FAMILIES[0].1).text_size(px(15.0)).truncate().group_hover(shows, |title| title.text_color(color(colors.accent))).child(title))
                    .child(div().mt(px(1.0)).text_size(px(13.0)).text_color(color(colors.muted)).child(duration(book.seconds)))
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(Leaf::Open(id)))),
            );
        }
        Some(div().child(heading("Read the most".into(), colors)).child(shelf))
    }

    /// How fast it goes, as one of the figures beside the goals.
    fn pace(&self, diary: &Diary, colors: Palette) -> Option<gpui::Div> {
        let (speed, change) = diary.speed()?;
        // As long as many novels are.
        let novel = if speed.is_words { 90_000 } else { 200_000 } * 60 / speed.a_minute.max(1);
        let than = match change {
            None => String::new(),
            Some(-9..=9) => "As fast as last month. ".to_owned(),
            Some(change) if change > 0 => format!("{change} more than last month. "),
            Some(change) => format!("{} fewer than last month. ", -change),
        };
        let unit = if speed.is_words { "words a minute" } else { "characters a minute" };
        Some(cell("Reading speed", colors).max_w(px(360.0)).child(
            div().h(px(36.0)).flex().items_center().gap(px(10.0)).child(div().flex_none().font_family(FAMILIES[0].1).text_size(px(26.0)).child(speed.a_minute.to_string()))
                .child(div().flex_1().min_w_0().truncate().pt(px(5.0)).text_size(px(13.0)).text_color(color(colors.muted)).child(unit)),
        ).child(div().text_size(px(13.0)).line_height(relative(1.45)).text_color(color(colors.muted)).child(format!("{than}A novel takes you about {}.", duration(novel)))))
    }


    fn goal_rows(diary: &Diary, goals: Goals) -> [GoalRow; 4] {
        let time = |minutes: u32| duration(i64::from(minutes) * 60);
        let of_time = |seconds: i64, minutes: u32| (duration(seconds), seconds as f32 / (minutes.max(1) * 60) as f32);
        let of_books = |done: usize, goal: u32| (done.to_string(), done as f32 / goal.max(1) as f32);
        [
            ("Each day", time(goals.day_minutes), goals.day_minutes > 0, of_time(diary.seconds_today(), goals.day_minutes), |goals, by| goals.day_minutes = step(goals.day_minutes, by * 5, 1_440)),
            ("Each week", time(goals.week_minutes), goals.week_minutes > 0, of_time(diary.seconds_this_week(), goals.week_minutes), |goals, by| goals.week_minutes = step(goals.week_minutes, by * 30, 10_080)),
            ("Books a month", goals.month_books.to_string(), goals.month_books > 0, of_books(diary.finished_this_month(), goals.month_books), |goals, by| goals.month_books = step(goals.month_books, by, 1_000)),
            ("Books a year", goals.year_books.to_string(), goals.year_books > 0, of_books(diary.finished_this_year(), goals.year_books), |goals, by| goals.year_books = step(goals.year_books, by, 10_000)),
        ]
    }

    /// The speed, and the goals that are set with how far each is.
    fn goals(&self, diary: &Diary, goals: Goals, colors: Palette) -> Option<gpui::Div> {
        // The goal for a day is the line across the week.
        let set = Self::goal_rows(diary, goals).into_iter().skip(1).filter(|row| row.2).map(|(name, goal, _, (done, part), _)| {
            cell(name, colors).max_w(px(280.0))
                .child(div().h(px(36.0)).flex().items_center().child(div().flex_1().min_w_0().truncate().font_family(FAMILIES[0].1).text_size(px(20.0)).child(done))
                    .child(div().text_size(px(13.0)).text_color(color(colors.muted)).child(format!("of {goal}"))))
                .child(div().mt(px(6.0)).h(px(3.0)).rounded(px(1.5)).bg(color(colors.line)).child(div().h_full().rounded(px(1.5)).bg(color(colors.accent)).w(relative(part.clamp(0.0, 1.0)))))
        });
        let cells: Vec<gpui::Div> = self.pace(diary, colors).into_iter().chain(set).collect();
        (!cells.is_empty()).then(|| div().flex().flex_wrap().gap_x(px(48.0)).gap_y(px(22.0)).children(cells))
    }

    /// Where the goals are changed: a small card below the word that opened it.
    fn goal_card(&self, diary: &Diary, goals: Goals, colors: Palette, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let button = |id: SharedString, sign: &'static str| {
            div().id(id.clone()).press(id, colors).size(px(32.0)).rounded(px(8.0)).flex().items_center().justify_center().text_size(px(18.0)).text_color(color(colors.muted)).cursor(CursorStyle::PointingHand)
                .hover(|button| button.text_color(color(colors.ink)).bg(color(colors.line).opacity(0.55))).child(sign)
        };
        let rows = Self::goal_rows(diary, goals).map(|(name, goal, is_set, _, change)| {
            let changing = |by: i32| {
                cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _, cx| {
                    this.reader.update(cx, |reader, cx| reader.change(cx, |settings| change(&mut settings.goals, by)));
                    cx.notify();
                })
            };
            div().h(px(44.0)).flex().items_center().text_size(px(14.0)).child(div().flex_1().child(name))
                .child(button(format!("{name}, less").into(), "−").when(!is_set, |less| less.opacity(0.35)).on_click(changing(-1)))
                .child(div().w(px(84.0)).text_center().when(!is_set, |goal| goal.text_color(color(colors.muted))).child(if is_set { goal } else { "None".into() }))
                .child(button(format!("{name}, more").into(), "+").on_click(changing(1)))
        });
        div().id("goal card").role(Role::Dialog).aria_label("Goals").occlude().w(px(320.0)).pl(px(20.0)).pr(px(12.0)).pt(px(16.0)).pb(px(12.0)).rounded(px(12.0)).bg(color(colors.paper)).border_1().border_color(color(colors.line)).shadow_lg()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(div().mb(px(6.0)).font_family(FAMILIES[0].1).text_size(px(17.0)).child("Goals")).children(rows)
    }
}

/// Its name, how much it is, whether it is set, what is done of it, and what a
/// step does.
type GoalRow = (&'static str, String, bool, (String, f32), fn(&mut Goals, i32));

/// One of the figures beside each other below today.
fn cell(name: &'static str, colors: Palette) -> gpui::Div {
    div().flex_1().min_w(px(170.0)).child(div().text_size(px(13.0)).text_color(color(colors.muted)).child(name))
}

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

/// Days of the first week that belong to the year before.
fn before_first(year: i16) -> i64 {
    first_day(year).weekday().to_monday_zero_offset().into()
}

struct Bar {
    name: &'static str,
    seconds: i64,
    is_now: bool,
    is_ahead: bool,
}

/// Bars with their time above and their name below.
fn bars_of(bars: &[Bar], most: i64, tall: f32, colors: Palette) -> gpui::Div {
    let short = |seconds: i64| match seconds / 60 {
        0 => " ".to_owned(),
        minutes @ 1..60 => format!("{minutes}m"),
        minutes => format!("{}h", (minutes as f32 / 60.0).round()),
    };
    bars.iter().fold(div().flex().items_end().gap(px(8.0)), |row, bar| {
        let part = (bar.seconds as f32 / most.max(1) as f32).clamp(0.0, 1.0);
        let tone = match bar.seconds >= 60 {
            true if bar.is_now => color(colors.accent),
            true => color(colors.accent).opacity(0.5),
            false => color(colors.line).opacity(if bar.is_ahead { 0.5 } else { 1.0 }),
        };
        row.child(
            div().flex_1().min_w_0().flex().flex_col().items_center()
                .child(div().h(px(18.0)).text_size(px(11.0)).text_color(color(colors.muted)).child(short(bar.seconds)))
                .child(div().w_full().max_w(px(44.0)).h(px((part * tall).max(3.0))).rounded(px(5.0)).bg(tone))
                .child(div().h(px(26.0)).pt(px(7.0)).text_size(px(12.0)).line_height(px(16.0)).text_color(color(if bar.is_now { colors.ink } else { colors.muted })).child(bar.name)),
        )
    })
}

fn days_in(year: i16) -> i64 {
    first_day(year).days_in_year().into()
}

impl Render for Reading {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = &self.reader.read(cx).settings;
        let (colors, goals) = (palette(&settings.theme, window.appearance()), settings.goals);
        let frame = frame(window);
        let content = page::content(window);
        let is_narrow = content < 720.0;
        self.tall = content / WEEKS * 7.0;
        let head = page::word("Goals", if goals == Goals::default() { "Set a goal" } else { "Change goals" }, false, colors).on_click(cx.listener(|this, _, _, cx| {
            this.sets_goals = !this.sets_goals;
            cx.notify();
        }));
        let mut above = div();
        let mut below = div();
        if self.diary.is_some() {
            let books = self.books(colors, goals, window.scale_factor(), cx);
            if let Some(diary) = &self.diary {
                let has_books = !diary.shown.finished.is_empty() || (goals.year_books > 0 && diary.year == diary.today.year());
                let most = self.most(diary, content, colors, window.scale_factor(), cx);
                above = above
                    .child(div().flex().items_center().child(div().flex_1().child(page::title("Reading time", content).text_size(px(20.0)))).child(head))
                    .child(div().mt(px(18.0)).flex().gap(px(if is_narrow { 28.0 } else { 64.0 })).when(is_narrow, |top| top.flex_col()).when(!is_narrow, |top| top.items_end())
                        .child(self.today(diary, goals, colors, is_narrow).map(|today| if is_narrow { today } else { today.flex_1().min_w_0() }))
                        .child(self.week(diary, goals, colors).map(|week| if is_narrow { week } else { week.w(px((content * 0.42).min(440.0))).flex_none() })))
                    .children(self.goals(diary, goals, colors).map(|goals| goals.mt(px(34.0))));
                below = below.child(self.year(diary, colors, is_narrow, cx))
                    .children(self.habits(diary, colors, is_narrow).map(|habits| habits.mt(px(44.0))))
                    .children(most.map(|most| most.mt(px(52.0))))
                    .when(has_books, |below| below.child(books.map(|books| books.mt(px(52.0)))));
            }
        }
        // Right below the word that opens it, wherever the page was scrolled to.
        let beside = (f32::from(window.viewport_size().width) - left(window) - frame - content) / 2.0;
        let above_card = top(window) + 90.0 + f32::from(self.scroll.offset().y);
        self.card.toward(if self.sets_goals { 1.0 } else { 0.0 }, !cx.reduce_motion());
        let now = Instant::now();
        let seen = self.card.at(now);
        if !self.card.is_done(now) {
            window.request_animation_frame();
        }
        let card = self.diary.as_ref().filter(|_| seen > 0.0).map(|diary| {
            div().id("around goals").absolute().inset_0().opacity(seen).when(self.sets_goals, |all| all.occlude()).on_click(cx.listener(|this, _, _, cx| {
                this.sets_goals = false;
                cx.notify();
            })).child(self.goal_card(diary, goals, colors, cx).absolute().top(px(above_card.max(top(window) + 8.0) - 10.0 * (1.0 - seen))).right(px(frame + beside)))
        });
        div().size_full().relative().p(px(frame)).pl(px(left(window))).pt(px(top(window))).track_focus(&self.focus).id("reading-page").role(Role::Group).aria_label("Reading").on_key_down(cx.listener(Self::key)).on_mouse_move(cx.listener(Self::moved)).child(
            scroller("reading", &self.scroll).size_full().flex().flex_col()
                .on_mouse_down(MouseButton::Navigate(gpui::NavigationDirection::Back), cx.listener(|_, _, _, cx| cx.emit(Leaf::Leave)))
                .child(page::centered(content, above).flex_none().pt(px(48.0)).pb(px(34.0)))
                .child(page::sheet(colors, window).flex_grow(1.0).flex_shrink_0().pt(px(34.0)).pb(px(64.0)).child(page::centered(content, below))),
        ).children(card)
    }
}
