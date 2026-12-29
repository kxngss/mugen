//! Writing formulas by hand: strokes are gathered while the pen moves on, and read as one
//! expression once it rests.

use super::{Desk, GAP, ask};
use crate::canvas::Canvas;
use crate::interface::motion::{PRESS, Paced, RELEASE, SETTLE, SETTLED};
use crate::interface::panel_controls::{hairline, pressable};
use crate::math::recognition;
use crate::object::frame::join;
use crate::object::{Object, extent};
use crate::tools::{Side, Source, Tool};
use rune::{El, TextStyle, Transition, Tx, text};
use std::sync::Arc;
use std::time::Duration;

/// Strokes that wait to be read, those of each expression together.
#[derive(Default)]
pub struct Groups {
    all: Vec<Group>,
    /// The clock when the pen was put down last.
    rest: Option<f64>,
}

struct Group {
    ids: Vec<u64>,
    area: [f64; 4],
}

#[cfg(test)]
impl Groups {
    /// How many strokes there are in each.
    pub fn waiting(&self) -> Vec<usize> {
        self.all.iter().map(|group| group.ids.len()).collect()
    }
}

/// Whether strokes belong to formulas now.
pub fn traces(c: &Canvas) -> bool {
    let now = &c.kit.now.math;
    c.picked() == Tool::Math && now.side == Side::Typing && now.source == Source::Trace
}

/// A stroke was added to the page. It goes on with what is close by, also with something that is
/// being read at the moment, which is then read again with it.
pub fn wrote(c: &mut Canvas, stroke: &Object) {
    if !traces(c) || c.guest.is_some() {
        return;
    }
    let area = stroke.bounds();
    let reach = c.kit.now.math.trace.gap / c.zoom();
    let near = |other: [f64; 4]| {
        let apart = |k: usize| {
            (area[k] - other[k + 2])
                .max(other[k] - area[k + 2])
                .max(0.0)
        };
        apart(0).hypot(apart(1)) <= reach
    };
    let mut group = Group {
        ids: Vec::new(),
        area,
    };
    let mut add = |ids: Vec<u64>, area: [f64; 4]| {
        group.ids.extend(ids);
        group.area = join(group.area, area);
    };
    let Desk {
        trace,
        asked,
        offers,
        ..
    } = &mut c.math;
    for asked in asked.extract_if(.., |a| a.turn.source == Source::Trace && near(a.turn.area)) {
        add(asked.turn.ids, asked.turn.area);
    }
    for turn in offers.extract_if(.., |turn| turn.source == Source::Trace && near(turn.area)) {
        add(turn.ids, turn.area);
    }
    for other in trace.all.extract_if(.., |other| near(other.area)) {
        add(other.ids, other.area);
    }
    group.ids.push(stroke.id);
    trace.all.push(group);
    trace.rest = None;
}

/// Whether the strokes are read without being told to. Nobody has the model fetched again that way
/// who did not want it.
fn by_itself(c: &Canvas) -> bool {
    c.kit.now.math.trace.auto && (recognition::MODEL.here() || !c.math.refused)
}

/// Runs each frame: has the strokes read when the pen has rested long enough, and those of an
/// expression that was left for another one at once.
pub fn poll(c: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    if c.math.trace.all.is_empty() {
        return false;
    }
    // Undone or erased meanwhile.
    let groups = std::mem::take(&mut c.math.trace.all);
    let left = groups.into_iter().filter_map(|mut group| {
        let own = |o: &&Arc<Object>| group.ids.contains(&o.id);
        let there: Vec<_> = c.objects().iter().filter(own).collect();
        group.area = extent(there.iter().copied())?;
        group.ids = there.iter().map(|o| o.id).collect();
        Some(group)
    });
    let left: Vec<Group> = left.collect();
    c.math.trace.all = left;
    if !by_itself(c) {
        // The button to have them read goes with the tool.
        if !traces(c) {
            c.math.trace.all.clear();
        }
        return false;
    }
    if c.live.is_some() {
        c.math.trace.rest = None;
    }
    let last = c.math.trace.all.len().saturating_sub(1);
    let mut ready: Vec<Group> = c.math.trace.all.drain(..last).collect();
    if c.live.is_none() {
        let since = *c.math.trace.rest.get_or_insert(clock);
        let wait = c.kit.now.math.trace.pause - (clock - since);
        if wait > 0.0 {
            tx.wake_after(Duration::from_secs_f64(wait));
        } else {
            ready.append(&mut c.math.trace.all);
        }
    }
    let any = !ready.is_empty();
    for group in ready {
        ask(c, Source::Trace, group.ids, group.area);
    }
    any
}

/// Has everything read that was written so far.
pub fn convert(c: &mut Canvas) {
    for group in std::mem::take(&mut c.math.trace.all) {
        ask(c, Source::Trace, group.ids, group.area);
    }
}

/// The button under what was written, where nothing happens by itself.
pub fn view(c: &Canvas, window: (f32, f32)) -> Option<El> {
    const SIZE: [f32; 2] = [82.0, 28.0];
    if !traces(c) || by_itself(c) || c.live.is_some() {
        return None;
    }
    let t = c.theme();
    let area = (c.math.trace.all.iter().map(|group| group.area)).reduce(join)?;
    let [x, y] = super::beside(c, area, SIZE, window);
    let button = pressable(
        "math-convert",
        tr!("tools.math.trace.convert_to_a_formula"),
        t,
        |c, _| convert(c),
    )
    .absolute(x, y + GAP / 2.0)
    .size(SIZE[0], SIZE[1])
    .center()
    .radius(SIZE[1] / 2.0)
    .fill(t.surface)
    .border(1.0, hairline(t))
    .press_scale(0.94)
    .press_motion(PRESS, RELEASE)
    .instant_changes()
    .transition(Transition::opacity().paced(SETTLE, SETTLED))
    .child(
        text(tr!("tools.math.trace.convert"))
            .font(TextStyle::new(12.5, 540.0))
            .color(t.ink),
    );
    Some(button)
}
