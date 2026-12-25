//! Reads the book aloud and keeps the page with the voice. Whoever turns the
//! page or goes elsewhere takes the voice along. A timer fades the voice and
//! the window out for those who fall asleep.

use gpui::Task;

use crate::motion::{LONG, MEDIUM, follow};
use crate::settings::{SPEEDS, SPEED_NAMES};
use crate::speech::Sentence;
use crate::voice::{self, Heard, Say};

use std::collections::VecDeque;

use super::*;

/// The controls are gone this long after the pointer moved.
const QUIET: Duration = Duration::from_millis(2200);
/// In minutes.
const TIMERS: [u64; 3] = [15, 30, 60];
const FADE: Duration = Duration::from_secs(30);
/// Sentences that fail one after another until it is given up.
const FAILURES: u8 = 3;

/// Something to tell in the window.
pub struct Tell(pub String);

impl gpui::EventEmitter<Tell> for Reader {}

pub(super) struct Aloud {
    voice: Sender<Say>,
    _hears: Task<()>,
    is_playing: bool,
    is_ready: bool,
    /// What is being said, or will be said next, and where.
    spoken: Option<(usize, Sentence)>,
    /// Which chapter the rest is in.
    chapter: usize,
    /// What comes after it in the same chapter.
    queue: VecDeque<Sentence>,
    /// Where to begin in a chapter whose text is on its way. The sentence
    /// there, or the first whole one after it.
    from: Option<(Place, bool)>,
    number: u64,
    failures: u8,
    has_spoken: bool,
    /// The page the voice was on, to notice when someone turns it.
    seen: Option<Place>,
    /// Someone went to another place.
    pub(super) leapt: bool,
}

/// When it is time to sleep.
pub(super) struct Sleep {
    minutes: u64,
    ends: Instant,
    _waits: Task<()>,
}

impl Reader {
    pub(super) fn toggle_aloud(&mut self, cx: &mut Context<Self>) {
        if self.aloud.is_some() {
            return self.stop_aloud(cx);
        }
        let Some(language) = self.book.as_ref().map(|book| book.language.clone()) else { return };
        self.stop_auto(cx);
        self.close_all(cx);
        let (voice, heard) = voice::start(language, SPEEDS[self.worn.voice]);
        let hears = cx.spawn(async move |this, cx| {
            while let Ok(heard) = heard.recv().await {
                if this.update(cx, |this, cx| this.heard(heard, cx)).is_err() {
                    return;
                }
            }
        });
        self.pointer_at = Instant::now();
        self.aloud = Some(Aloud {
            voice, _hears: hears, is_playing: true, is_ready: false, spoken: None, chapter: 0, queue: VecDeque::new(), from: None, number: 0, failures: 0, has_spoken: false, seen: None, leapt: false,
        });
        self.play(self.place, false, cx);
        cx.notify();
    }

    pub(super) fn stop_aloud(&mut self, cx: &mut Context<Self>) {
        // The voice stops when nobody can speak to it any more.
        if self.aloud.take().is_some() {
            if self.auto.is_none() {
                self.sleep = None;
            }
            cx.notify();
        }
    }

    pub(super) fn pause_aloud(&mut self, cx: &mut Context<Self>) {
        self.pointer_at = Instant::now();
        let Some(aloud) = &mut self.aloud else { return };
        aloud.is_playing = !aloud.is_playing;
        if aloud.is_playing {
            self.say_again(cx);
        } else {
            aloud.number += 1;
            _ = aloud.voice.send(Say::Hush);
        }
        cx.notify();
    }

    /// Goes on with the sentence that was begun.
    fn say_again(&mut self, cx: &mut Context<Self>) {
        let (place, exactly) = match self.aloud.as_ref().and_then(|aloud| aloud.spoken.as_ref()) {
            Some((chapter, sentence)) => ((*chapter, sentence.start), true),
            None => (self.place, false),
        };
        self.play(place, exactly, cx);
    }

    pub(super) fn speak_faster(&mut self, by: isize, cx: &mut Context<Self>) {
        self.pointer_at = Instant::now();
        let speed = self.worn.voice.saturating_add_signed(by).min(SPEEDS.len() - 1);
        self.change(cx, |settings| settings.voice = speed);
        if let Some(aloud) = &self.aloud {
            _ = aloud.voice.send(Say::Speed(SPEEDS[speed]));
            if aloud.is_playing {
                self.say_again(cx);
            }
        }
    }

    /// Reads on from the sentence at this place.
    pub(super) fn read_from(&mut self, place: Place, cx: &mut Context<Self>) {
        if let Some(aloud) = &mut self.aloud {
            aloud.is_playing = true;
        }
        self.play(place, true, cx);
    }

    /// Has the text of the chapter come, and begins there.
    fn play(&mut self, place: Place, exactly: bool, cx: &mut Context<Self>) {
        let Some(aloud) = &mut self.aloud else { return };
        aloud.number += 1;
        aloud.queue.clear();
        (aloud.from, aloud.leapt) = (Some((place, exactly)), false);
        _ = aloud.voice.send(Say::Hush);
        _ = self.asks.send(Ask::Prose(place.0));
        cx.notify();
    }

    pub(super) fn prose_came(&mut self, chapter: usize, sentences: Vec<Sentence>, cx: &mut Context<Self>) {
        let last = self.book.as_ref().map_or(0, |book| book.weights.len());
        let shown = self.visible().filter(|(shown, _)| *shown == chapter).map(|(_, range)| range);
        let Some(aloud) = &mut self.aloud else { return };
        let Some((place, exactly)) = aloud.from.filter(|(place, _)| place.0 == chapter) else { return };
        let within = sentences.iter().position(|sentence| sentence.end > place.1);
        // A page often starts in the middle of a sentence. The first whole
        // one is better, if it is on the page.
        let whole = sentences.iter().position(|sentence| sentence.start >= place.1).filter(|&next| !exactly && shown.is_some_and(|range| range.contains(&sentences[next].start)));
        match whole.or(within) {
            Some(first) => {
                aloud.chapter = chapter;
                aloud.queue = sentences.into_iter().skip(first).collect();
                aloud.from = None;
                self.say_next(cx);
            }
            // Pages may have nothing to say, such as pictures.
            None if chapter + 1 < last => {
                aloud.from = Some(((chapter + 1, 0), true));
                _ = self.asks.send(Ask::Prose(chapter + 1));
            }
            None => {
                if !aloud.has_spoken {
                    cx.emit(Tell("There is no text to read aloud here.".into()));
                }
                self.stop_aloud(cx);
            }
        }
    }

    fn say_next(&mut self, cx: &mut Context<Self>) {
        let Some(aloud) = self.aloud.as_mut().filter(|aloud| aloud.is_ready && aloud.is_playing && aloud.from.is_none()) else { return };
        if let Some(sentence) = aloud.queue.pop_front() {
            let chapter = aloud.chapter;
            aloud.number += 1;
            _ = aloud.voice.send(Say::Text(aloud.number, sentence.text.clone()));
            let start = sentence.start;
            aloud.spoken = Some((chapter, sentence));
            self.keep_up((chapter, start), cx);
        } else if self.book.as_ref().is_some_and(|book| aloud.chapter + 1 < book.weights.len()) {
            aloud.from = Some(((aloud.chapter + 1, 0), true));
            _ = self.asks.send(Ask::Prose(aloud.chapter + 1));
        } else {
            self.stop_aloud(cx);
        }
        cx.notify();
    }

    fn heard(&mut self, heard: Heard, cx: &mut Context<Self>) {
        let Some(aloud) = &mut self.aloud else { return };
        match heard {
            Heard::Ready => {
                aloud.is_ready = true;
                self.say_next(cx);
            }
            Heard::Done(number) if number == aloud.number => {
                (aloud.failures, aloud.has_spoken) = (0, true);
                self.say_next(cx);
            }
            Heard::Failed(number) if number == aloud.number => {
                // One strange sentence can be left out, but not all of them.
                aloud.failures += 1;
                if aloud.failures < FAILURES {
                    return self.say_next(cx);
                }
                cx.emit(Tell("The voice could not read this aloud.".into()));
                self.stop_aloud(cx);
            }
            Heard::Done(_) | Heard::Failed(_) => {}
            Heard::NoVoice => {
                cx.emit(Tell("There is no voice on this computer yet. Install “espeak-ng”, then try again.".into()));
                self.stop_aloud(cx);
            }
            Heard::NoService => {
                cx.emit(Tell("Reading aloud needs “speech-dispatcher” and a voice such as “espeak-ng”.".into()));
                self.stop_aloud(cx);
            }
        }
    }

    // The page and the voice.

    fn shows(&self, place: Place) -> bool {
        let Some(shown) = &self.shown else { return false };
        if !shown.plates.is_empty() {
            return shown.plates.iter().any(|piece| piece.laid.chapter == place.0);
        }
        if let Some(y) = shown.y {
            let at = strip::height_of(&shown.laid.pages, place.1);
            return shown.laid.chapter == place.0 && at >= y - 1.0 && at + self.line() * 2.0 <= y + shown.desk.height;
        }
        self.visible().is_some_and(|(chapter, range)| chapter == place.0 && range.contains(&place.1))
    }

    /// Turns the page to what is said now.
    fn keep_up(&mut self, place: Place, cx: &mut Context<Self>) {
        if self.shows(place) || !self.is_in_view {
            return;
        }
        let shown = self.shown.as_ref().filter(|shown| shown.plates.is_empty() && shown.laid.chapter == place.0);
        let strip = shown.and_then(|shown| Some(strip::height_of(&shown.laid.pages, place.1) - shown.y?));
        let is_next = shown.is_some_and(|shown| shown.y.is_none() && shown.laid.pages.get(shown.at + shown.desk.columns..).is_some_and(|after| after.iter().take(shown.desk.columns).any(|page| (page.start..page.end).contains(&place.1))));
        match strip {
            Some(by) => self.roll(by - self.line(), cx),
            None if is_next => self.turn(true, cx),
            None => self.go(place, cx),
        }
        let seen = self.page_now();
        if let Some(aloud) = &mut self.aloud {
            (aloud.leapt, aloud.seen) = (false, seen);
        }
    }

    /// Which page is shown. Nothing on a strip, along which one looks around.
    fn page_now(&self) -> Option<Place> {
        let shown = self.shown.as_ref().filter(|shown| shown.y.is_none())?;
        Some(shown.plates.first().map_or_else(|| (shown.laid.chapter, shown.pages().first().map_or(0, |page| page.start)), |piece| (piece.laid.chapter, 0)))
    }

    /// Called with every frame: has someone gone elsewhere, the voice goes along.
    pub(super) fn mind_voice(&mut self, cx: &mut Context<Self>) {
        if self.aloud.is_none() || self.going.is_some() {
            return;
        }
        let now = self.page_now();
        let is_there = self.aloud.as_ref().and_then(|aloud| aloud.spoken.as_ref()).is_none_or(|(chapter, sentence)| self.shows((*chapter, sentence.start)));
        let Some(aloud) = &mut self.aloud else { return };
        let has_turned = now != aloud.seen && aloud.seen.is_some() && now.is_some();
        let has_left = has_turned || std::mem::take(&mut aloud.leapt);
        aloud.seen = now;
        if has_left && !is_there && aloud.from.is_none() {
            if aloud.is_playing {
                self.play(self.place, false, cx);
            } else {
                (aloud.spoken, aloud.from) = (None, None);
                aloud.queue.clear();
            }
        }
    }

    /// The sentence that is read, to be colored.
    pub(super) fn said_now(&self) -> Option<(usize, std::ops::Range<u32>)> {
        let (chapter, sentence) = self.aloud.as_ref()?.spoken.as_ref()?;
        Some((*chapter, sentence.start..sentence.end))
    }

    // Falling asleep.

    /// Off, then 15, 30 and 60 minutes, then off again.
    pub(super) fn next_sleep(&mut self, cx: &mut Context<Self>) {
        self.pointer_at = Instant::now();
        let next = match &self.sleep {
            None => Some(TIMERS[0]),
            Some(sleep) => TIMERS.into_iter().find(|minutes| *minutes > sleep.minutes),
        };
        self.sleep = None;
        if let Some(minutes) = next {
            self.sleep_in(minutes, cx);
        }
        self.quieten(0.0);
        cx.notify();
    }

    fn sleep_in(&mut self, minutes: u64, cx: &mut Context<Self>) {
        let ends = Instant::now() + Duration::from_secs(minutes * 60);
        let waits = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(minutes * 60).saturating_sub(FADE)).await;
            loop {
                let is_over = this.update(cx, |this, cx| {
                    let dark = this.darkness();
                    this.quieten(dark);
                    if dark >= 1.0 {
                        this.fall_asleep(cx);
                    }
                    cx.notify();
                    dark >= 1.0
                });
                if is_over.unwrap_or(true) {
                    return;
                }
                cx.background_executor().timer(Duration::from_millis(100)).await;
            }
        });
        self.sleep = Some(Sleep { minutes, ends, _waits: waits });
    }

    fn quieten(&self, dark: f32) {
        if let Some(aloud) = &self.aloud {
            _ = aloud.voice.send(Say::Volume(1.0 - dark));
        }
    }

    fn fall_asleep(&mut self, cx: &mut Context<Self>) {
        self.is_asleep = true;
        if self.aloud.as_ref().is_some_and(|aloud| aloud.is_playing) {
            self.pause_aloud(cx);
        }
        if self.moves_itself() {
            self.pause_auto(cx);
        }
        self.quieten(0.0);
    }

    /// How dark the window is for the one who falls asleep, from 0 to 1.
    pub fn darkness(&self) -> f32 {
        match &self.sleep {
            _ if self.is_asleep => 1.0,
            Some(sleep) => 1.0 - (sleep.ends.saturating_duration_since(Instant::now()).as_secs_f32() / FADE.as_secs_f32()).min(1.0),
            None => 0.0,
        }
    }

    /// Someone is still awake. True if that was in doubt, so that the key or
    /// the click that told it does nothing else.
    pub fn wake(&mut self, cx: &mut Context<Self>) -> bool {
        let dark = self.darkness();
        if dark == 0.0 {
            return false;
        }
        let minutes = self.sleep.take().map(|sleep| sleep.minutes);
        if !std::mem::take(&mut self.is_asleep) && let Some(minutes) = minutes {
            self.sleep_in(minutes, cx);
        }
        self.quieten(0.0);
        self.pointer_at = Instant::now();
        cx.notify();
        true
    }

    pub(super) fn sleep_word(&self) -> String {
        self.sleep.as_ref().map_or_else(|| "Sleep timer".into(), |sleep| {
            let left = sleep.ends.saturating_duration_since(Instant::now()).as_secs();
            format!("Sleep in {} min", left.div_ceil(60).max(1))
        })
    }

    /// Pause, speed, the timer and stop. Gone again soon, unless it is paused.
    pub(super) fn aloud_bar(&self, colors: Palette, now: Instant, window: &mut Window, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let aloud = self.aloud.as_ref()?;
        let is_there = !aloud.is_playing || !aloud.is_ready || now.saturating_duration_since(self.pointer_at) < QUIET;
        let seen = follow("aloud comes", if is_there { 1.0 } else { 0.0 }, if is_there { MEDIUM } else { LONG }, window, cx);
        if seen < 0.01 {
            return None;
        }
        let pause = if aloud.is_playing { "Pause" } else { "Go on" };
        Some(
            bar_over(FOOT + 12.0).opacity(seen).child(
                bar_of("aloud", colors)
                    .child(bar_word("wait", pause, colors).w(px(62.0)).text_color(color(colors.ink)).child(pause).on_click(cx.listener(|this, _, _, cx| this.pause_aloud(cx))))
                    .child(bar_line(colors))
                    .child(bar_word("slower", "Slower", colors).text_size(px(17.0)).child("−").on_click(cx.listener(|this, _, _, cx| this.speak_faster(-1, cx))))
                    .child(div().w(px(44.0)).text_center().text_color(color(colors.ink)).child(SPEED_NAMES[self.worn.voice]))
                    .child(bar_word("faster", "Faster", colors).text_size(px(17.0)).child("+").on_click(cx.listener(|this, _, _, cx| this.speak_faster(1, cx))))
                    .child(bar_line(colors))
                    .child(bar_word("sleep", "Sleep timer", colors).child(self.sleep_word()).on_click(cx.listener(|this, _, _, cx| this.next_sleep(cx))))
                    .child(bar_word("stop", "Stop", colors).child("Stop").on_click(cx.listener(|this, _, _, cx| this.stop_aloud(cx)))),
            ),
        )
    }
}

/// Where the controls of something that goes on by itself are.
pub(super) fn bar_over(bottom: f32) -> gpui::Div {
    div().absolute().bottom(px(bottom)).left_0().right_0().flex().justify_center()
}

pub(super) fn bar_of(id: &'static str, colors: Palette) -> Stateful<gpui::Div> {
    div().id(id).occlude().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .p(px(5.0)).flex().items_center().rounded(px(12.0)).text_size(px(13.0)).bg(color(colors.surface)).border_1().border_color(color(colors.line)).shadow_md()
}

pub(super) fn bar_word(id: &'static str, name: &'static str, colors: Palette) -> Stateful<gpui::Div> {
    div().id(id).press(name, colors).h(px(34.0)).min_w(px(34.0)).px(px(10.0)).flex().items_center().justify_center().rounded(px(8.0)).cursor(CursorStyle::PointingHand)
        .text_color(color(colors.muted)).hover(|word| word.text_color(color(colors.ink)).bg(color(colors.line).opacity(0.45)))
}

pub(super) fn bar_line(colors: Palette) -> gpui::Div {
    div().w(px(1.0)).h(px(18.0)).mx(px(5.0)).bg(color(colors.line))
}
