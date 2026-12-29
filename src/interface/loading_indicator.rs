//! What shows while something is being read: Mugen's sign, which paints
//! itself over and over, and a line that fills as far as the work has come. Both stand only for work that
//! is really going on, and only once that takes long enough to notice.

use crate::app_settings::Set;
use crate::canvas::Canvas;
use crate::file::progress::Now;
use crate::file::{self, import};
use crate::interface::motion::{self, HOVER, Paced};
use crate::interface::mugen_sign;
use crate::interface::surfaces::words;
use crate::interface::theme::Theme;
use crate::{together, tools};
use rune::{Color, El, LineCap, LiveShape, Shape, Transition, Tx, canvas_live, col, el};
use std::cell::Cell;
use std::time::Duration;

/// Seconds after which something takes long enough to say so, and to say why.
const LATE: f64 = 0.35;
const LONG: f64 = 5.0;
/// Seconds for the sign to be painted and to go again, and the shares of that at which it is whole,
/// begins to go and is gone.
const TURN: f64 = 2.4;
const WHOLE: f64 = 0.5;
const GOES: f64 = 0.62;
const GONE: f64 = 0.95;
/// How thick the line is, and how much of it moves along while nobody can tell how far the work is.
const LINE: f32 = 3.0;
const PIECE: f32 = 0.28;

/// How long something has taken so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Wait {
    Short,
    Late,
    Long,
}

struct Work {
    what: String,
    since: f64,
    wait: Wait,
    now: Now,
}

pub struct Loader {
    shape: LiveShape,
    /// The piece that moves along the line, and how long that was last drawn.
    piece: LiveShape,
    long: Cell<f32>,
    all: Vec<Work>,
}

impl Default for Loader {
    fn default() -> Self {
        Self {
            shape: LiveShape::new(Shape::new()),
            piece: LiveShape::new(Shape::new()),
            long: Cell::new(0.0),
            all: Vec::new(),
        }
    }
}

impl Loader {
    pub fn wait(&self, what: &str) -> Wait {
        let work = self.all.iter().find(|work| work.what == what);
        work.map_or(Wait::Short, |work| work.wait)
    }

    pub fn late(&self, what: &str) -> bool {
        self.wait(what) >= Wait::Late
    }

    pub fn mark(&self, size: f32) -> El {
        canvas_live(&self.shape).size(size, size).a11y_hidden()
    }

    /// What is happening to something right now, and how far along that is.
    pub fn progress(&self, what: &str, width: f32, t: &Theme) -> El {
        let work = self.all.iter().find(|work| work.what == what);
        let now = work.map_or(Now::default(), |work| work.now);
        let line = el()
            .size(width, LINE)
            .clip_rounded(LINE / 2.0)
            .fill(t.highlight.alpha(0.10));
        let line = match now.share() {
            // What comes next starts again, so it is another line.
            Some(share) => line.child(
                el().key(format!("done-{:?}", now.doing))
                    .absolute(0.0, 0.0)
                    .size(width * share, LINE)
                    .radius(LINE / 2.0)
                    .fill(t.readout)
                    .motion(HOVER.spring())
                    .transition(Transition::opacity().paced(HOVER, HOVER)),
            ),
            None => {
                self.long.set(width);
                line.child(canvas_live(&self.piece).size(width, LINE))
            }
        };
        let told = now.words();
        let bar = col()
            .key(format!("progress-{what}"))
            .role("progressbar")
            .label(told.clone())
            .w(width)
            .gap(7.0)
            .child(words(told, 12.0, t.quiet).truncate().a11y_hidden())
            .child(line);
        match now.share() {
            Some(share) => bar.range_value(f64::from((share * 100.0).floor()), 0.0, 100.0),
            None => bar,
        }
    }
}

/// Runs each frame after everything that reads. Costs nothing while nothing takes long.
pub fn poll(c: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    let mut whats = file::waits(c);
    whats.extend(import::waits(c));
    whats.extend(together::waits(c));
    whats.extend(tools::image::waits(c));
    whats.extend(tools::math::waits(c));
    whats.extend(tools::convert_speech::waits(c));
    if whats.is_empty() && c.loader.all.is_empty() {
        return false;
    }
    let told = |all: &[Work]| -> Vec<(String, Wait, Now)> {
        let late = all.iter().filter(|work| work.wait > Wait::Short);
        late.map(|work| (work.what.clone(), work.wait, work.now))
            .collect()
    };
    let before = told(&c.loader.all);
    let start = |what: &String| c.loader.all.iter().find(|work| work.what == *what);
    let all: Vec<Work> = whats
        .into_iter()
        .map(|(what, now)| {
            let since = start(&what).map_or(clock, |work| work.since);
            let wait = match clock - since {
                past if past >= LONG => Wait::Long,
                past if past >= LATE => Wait::Late,
                _ => Wait::Short,
            };
            Work {
                what,
                since,
                wait,
                now,
            }
        })
        .collect();
    let late = all.iter().filter(|work| work.wait > Wait::Short);
    let first = late.map(|work| work.since + LATE).reduce(f64::min);
    let plays = c.plays(Set::Feedback);
    if let Some(first) = first {
        let past = if plays { clock - first } else { 0.0 };
        let color = c.theme().readout;
        let past = past * motion::rate();
        let along = plays.then_some(past / TURN);
        c.loader.shape.set(drawn(along, color));
        c.loader
            .piece
            .set(moving(along, c.loader.long.get(), color));
    }
    if first.is_some() {
        // Without motion there are still counts to keep up with.
        let next = if plays { 0.0 } else { 0.1 };
        tx.wake_after(Duration::from_secs_f64(next));
    } else {
        let next = all.iter().filter_map(|work| match work.wait {
            Wait::Short => Some(work.since + LATE),
            Wait::Late => Some(work.since + LONG),
            Wait::Long => None,
        });
        if let Some(next) = next.reduce(f64::min) {
            tx.wake_after(Duration::from_secs_f64((next - clock).max(0.001)));
        }
    }
    c.loader.all = all;
    told(&c.loader.all) != before
}

/// Between which moments of its painting the sign is there, after this share of a turn. It goes the
/// way it came.
fn there(share: f64) -> [f32; 2] {
    let ease = |from: f64, to: f64| {
        let v = ((share - from) / (to - from)).clamp(0.0, 1.0);
        (v * v * (3.0 - 2.0 * v)) as f32
    };
    [ease(GOES, GONE), ease(0.0, WHOLE)]
}

/// The piece on its way along a line `long` points long, after so many times. Without motion the
/// whole line is lit instead, as a piece that stands still would look like a share.
fn moving(along: Option<f64>, long: f32, color: Color) -> Shape {
    let half = LINE / 2.0;
    let line = |from: f32, to: f32, color| {
        Shape::new()
            .segment([from, half], [to, half], LINE, LineCap::Round, color)
            .view_box(long.max(1.0), LINE)
    };
    let Some(along) = along else {
        return line(0.0, long, color.alpha(color.a * 0.35));
    };
    let share = along.rem_euclid(1.0) as f32;
    let eased = share * share * (3.0 - 2.0 * share);
    let from = eased * (1.0 + PIECE) - PIECE;
    line(from * long, (from + PIECE) * long, color)
}

/// The sign after so many turns. Without motion it is simply there.
fn drawn(along: Option<f64>, color: Color) -> Shape {
    let [from, to] = along.map_or([0.0, 1.0], |along| there(along.rem_euclid(1.0)));
    Shape::new()
        .fill_path(&mugen_sign::painted(from, to), color)
        .view_box(mugen_sign::SIDE, mugen_sign::SIDE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sign_paints_itself_over_and_over() {
        let color = Color::WHITE;
        assert_eq!(
            [0.0, 0.55, 0.99].map(there),
            [[0.0; 2], [0.0, 1.0], [1.0; 2]]
        );
        assert!(drawn(Some(0.2), color) != drawn(Some(0.4), color));
        assert!(drawn(Some(0.25), color) == drawn(Some(1.25), color));
        assert!(drawn(None, color) == drawn(Some(0.55), color));
        // What nobody can measure moves, and claims no share while it may not.
        let at = |along| moving(along, 200.0, color);
        assert!(at(Some(0.2)) != at(Some(0.6)) && at(Some(0.0)) == at(Some(1.0)));
        assert!(at(None) != at(Some(0.5)));
    }
}
