//! A timer for those who fall asleep while the text moves by itself. It fades
//! the window out, and then the text waits.

use gpui::Task;

use super::*;

/// In minutes.
const TIMERS: [u64; 3] = [15, 30, 60];
const FADE: Duration = Duration::from_secs(30);

/// When it is time to sleep.
pub(super) struct Sleep {
    minutes: u64,
    ends: Instant,
    _waits: Task<()>,
}

impl Reader {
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
        cx.notify();
    }

    fn sleep_in(&mut self, minutes: u64, cx: &mut Context<Self>) {
        let ends = Instant::now() + Duration::from_secs(minutes * 60);
        let waits = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(minutes * 60).saturating_sub(FADE)).await;
            loop {
                let is_over = this.update(cx, |this, cx| {
                    let dark = this.darkness();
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

    fn fall_asleep(&mut self, cx: &mut Context<Self>) {
        self.is_asleep = true;
        if self.moves_itself() {
            self.pause_auto(cx);
        }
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
}
