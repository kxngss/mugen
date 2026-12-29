//! The user's own Pomodoro timer: focus and short breaks in turn, and a long break after some of
//! them. It lasts until it is stopped or Mugen closes. The chip that shows it is in `together::status_chips`.

use crate::app_settings::{Set, get, on};
use crate::audio::app_sounds;
use crate::canvas::Canvas;
use crate::together::status_chips::length;
use rune::Tx;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Focus,
    Short,
    Long,
}

impl Part {
    fn name(self) -> &'static str {
        match self {
            Self::Focus => tr!("pomodoro.focus"),
            Self::Short => tr!("pomodoro.short_break"),
            Self::Long => tr!("pomodoro.long_break"),
        }
    }

    /// What is said as it begins.
    fn call(self) -> &'static str {
        match self {
            Self::Focus => tr!("pomodoro.time_to_focus"),
            Self::Short => tr!("pomodoro.time_for_a_short_break"),
            Self::Long => tr!("pomodoro.time_for_a_long_break"),
        }
    }

    fn lasts(self) -> Duration {
        let minutes = get(match self {
            Self::Focus => Set::FocusFor,
            Self::Short => Set::ShortFor,
            Self::Long => Set::LongFor,
        });
        Duration::from_secs_f64(minutes * 60.0)
    }
}

pub struct Pomodoro {
    part: Part,
    /// How often the user focused since the last long break.
    done: u32,
    /// What was left of the part at `since`, or is while it is paused.
    left: Duration,
    /// When it last went on. The frame clock is not used, as it may stand still without frames.
    since: Option<Instant>,
    /// The seconds the chip shows.
    shown: u64,
}

impl Pomodoro {
    fn new() -> Self {
        let left = Part::Focus.lasts();
        Self {
            part: Part::Focus,
            done: 0,
            left,
            since: None,
            shown: left.as_secs(),
        }
    }

    fn left(&self, now: Instant) -> Duration {
        let past = self.since.map_or(Duration::ZERO, |since| now.saturating_duration_since(since));
        self.left.saturating_sub(past)
    }

    fn next(&mut self, runs: bool, now: Instant) {
        self.part = if self.part == Part::Focus {
            self.done += 1;
            if self.done >= get(Set::LongAfter) as u32 {
                self.done = 0;
                Part::Long
            } else {
                Part::Short
            }
        } else {
            Part::Focus
        };
        self.left = self.part.lasts();
        self.since = runs.then_some(now);
    }

    /// The part and what is left of it, in words.
    pub fn says(&self) -> String {
        format!("{} {}", self.part.name(), length(self.shown))
    }
}

pub fn runs(c: &Canvas) -> bool {
    c.pomodoro.as_ref().is_some_and(|timer| timer.since.is_some())
}

/// Starts it, or goes on where it was paused.
pub fn start(c: &mut Canvas, tx: &mut Tx) {
    let timer = c.pomodoro.get_or_insert_with(Pomodoro::new);
    timer.since.get_or_insert_with(Instant::now);
    tx.wake_after(Duration::ZERO);
}

pub fn pause(c: &mut Canvas, _: &mut Tx) {
    if let Some(timer) = &mut c.pomodoro {
        timer.left = timer.left(Instant::now());
        timer.since = None;
    }
}

/// Ends the part early. The next one is paused if this one is.
pub fn skip(c: &mut Canvas, tx: &mut Tx) {
    if let Some(timer) = &mut c.pomodoro {
        timer.next(timer.since.is_some(), Instant::now());
        tx.wake_after(Duration::ZERO);
    }
}

pub fn stop(c: &mut Canvas, _: &mut Tx) {
    c.pomodoro = None;
}

/// Runs each frame, and asks for one a second while the timer runs.
pub fn step(c: &mut Canvas, tx: &mut Tx) -> bool {
    let Some(timer) = &mut c.pomodoro else {
        return false;
    };
    let now = Instant::now();
    let ends = timer.since.is_some() && timer.left(now).is_zero();
    if ends {
        timer.next(on(Set::PartsFlow), now);
    }
    let left = timer.left(now).as_secs_f64();
    if timer.since.is_some() {
        let next = left - (left.ceil() - 1.0);
        tx.wake_after(Duration::from_secs_f64(next.clamp(0.02, 1.0)));
    }
    let shown = left.ceil() as u64;
    let changed = std::mem::replace(&mut timer.shown, shown) != shown;
    if ends {
        let call = timer.part.call();
        c.say(call);
        if on(Set::PartsRing) {
            app_sounds::ring();
        }
    }
    changed || ends
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breaks_follow_focus_and_every_fourth_is_long() {
        let now = Instant::now();
        let mut timer = Pomodoro::new();
        timer.since = Some(now);
        let minutes = |n: u64| Duration::from_secs(n * 60);
        assert_eq!(timer.left(now + minutes(10)), minutes(15));
        assert_eq!(timer.left(now + minutes(40)), Duration::ZERO);
        let mut breaks = Vec::new();
        for _ in 0..5 {
            timer.next(true, now);
            breaks.push(timer.part);
            timer.next(false, now);
            assert_eq!((timer.part, timer.since), (Part::Focus, None));
        }
        let [short, long] = [Part::Short, Part::Long];
        assert_eq!(breaks, [short, short, short, long, short]);
        // Paused, nothing goes by.
        assert_eq!(timer.left(now + minutes(40)), minutes(25));
    }
}
