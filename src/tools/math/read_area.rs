//! Marking a part of the board to have everything in it read as a formula.

use super::ask;
use crate::canvas::Canvas;
use crate::object::Object;
use crate::object::frame::{around, join};
use crate::tools::{Goes, Region, Source, Work, eraser};
use rune::{Drag, Phase, Tx};

/// Points a press moves before it marks something.
const SLOP: f64 = 5.0;

/// A part of the world being marked.
pub struct Marking {
    from: [f64; 2],
    path: Vec<[f64; 2]>,
}

impl Marking {
    pub fn outline(&self, region: Region) -> Vec<[f64; 2]> {
        eraser::area(region, self.from, &self.path)
    }
}

pub fn drag(c: &mut Canvas, d: &Drag, _: &mut Tx) {
    let at = c.world([d.x, d.y]);
    match d.phase {
        Phase::Down => {
            c.finish_editing();
            c.selection.clear();
            // Whoever can only look may still copy the LaTeX.
            if c.kit.now.math.area.goes != Goes::Copy && c.barred() {
                return;
            }
            c.work = Work::Area(Marking {
                from: at,
                path: vec![at],
            });
        }
        Phase::Move => {
            if let Work::Area(marking) = &mut c.work {
                marking.path.push(at);
            }
        }
        Phase::Up => {
            let Work::Area(mut marking) = std::mem::take(&mut c.work) else {
                return;
            };
            marking.path.push(at);
            if !d.escaped() && !d.cancelled() {
                read(c, &marking);
            }
        }
    }
}

/// Has what is in the area read.
fn read(c: &mut Canvas, marking: &Marking) {
    let set = &c.kit.now.math.area;
    let line = marking.outline(set.region);
    let Some(area) = around(line.iter().copied()) else {
        return;
    };
    let [l, t, r, b] = area;
    if (r - l).max(b - t) * c.zoom() < SLOP {
        return;
    }
    let marked = |o: &Object| c.shows(o) && set.on.takes(o) && eraser::inside(o, &line, set.reach);
    let mut whole = area;
    let mut ids = Vec::new();
    for object in c.objects().iter().filter(|o| marked(o)) {
        ids.push(object.id);
        // The edge may cut off a bit of what is meant. Of something large, only the part inside is.
        let own = object.bounds();
        if share(own, area) >= 0.5 {
            whole = join(whole, own);
        }
    }
    if ids.is_empty() {
        return c.say(tr!("tools.math.area.there_is_nothing_to_read_there"));
    }
    ask(c, Source::Select, ids, whole);
}

/// How much of a box lies in another, from 0 to 1.
fn share(own: [f64; 4], area: [f64; 4]) -> f64 {
    let part = |k: usize| {
        let long = own[k + 2] - own[k];
        let inside = own[k + 2].min(area[k + 2]) - own[k].max(area[k]);
        if long > 0.0 {
            (inside / long).clamp(0.0, 1.0)
        } else {
            f64::from(u8::from(inside >= 0.0))
        }
    };
    part(0) * part(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_share_of_a_box_that_is_marked_counts() {
        let area = [0.0, 0.0, 100.0, 100.0];
        assert_eq!(share([10.0, 10.0, 20.0, 20.0], area), 1.0);
        assert_eq!(share([90.0, 0.0, 110.0, 10.0], area), 0.5);
        assert!(share([-500.0, -500.0, 500.0, 500.0], area) < 0.1);
        // A line has no height.
        assert_eq!(share([10.0, 50.0, 20.0, 50.0], area), 1.0);
    }
}
