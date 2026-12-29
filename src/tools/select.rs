//! Selecting and arranging: moving, scaling, turning, aligning and stacking what is on the page.

pub(crate) mod arrange;
pub(crate) mod handles;
pub(crate) mod transform;

use super::eraser::{area, inside};
use super::tool_options::{Place, Tools, degrees};
use super::{Combine, Field, Value, data, image, link, text};
use crate::canvas::Canvas;
use crate::object::frame::{Frame, join};
use crate::object::{Body, Object, shape};
use crate::tools::mind_map;
use arrange::{copies, duplicates};
use handles::grip_at;
use rune::{Drag, Mods, Phase, Tx};
use std::collections::HashSet;
use std::sync::Arc;
use transform::{gripped, snap, stretch, turn_around};

type List = Vec<Arc<Object>>;

/// Points a press moves before it drags what it is on.
const SLOP: f64 = 3.0;

/// A handle around the selection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grip {
    /// A side or corner: -1, 0 or 1 across and down.
    Edge(f64, f64),
    Turn,
    /// An end of a line.
    End(usize),
    /// Where an elbow turns or how far a curve swings.
    Bend,
    /// The words on a line.
    Label,
}

/// A press on the board that has not ended.
pub struct Work {
    act: Act,
    from: [f64; 2],
    at: [f64; 2],
    moved: bool,
    before: List,
}

enum Act {
    Move {
        /// The box of what moves.
        rect: [f64; 4],
        /// What a click without a drag leaves selected.
        click: Option<Vec<u64>>,
        copied: bool,
    },
    Grip {
        grip: Grip,
        frame: Frame,
    },
    Area {
        path: Vec<[f64; 2]>,
        base: Vec<u64>,
        how: Combine,
    },
}

impl Canvas {
    /// What is selected, in the order it is stacked.
    pub fn selected(&self) -> List {
        if self.selection.is_empty() {
            return Vec::new();
        }
        self.objects()
            .iter()
            .filter(|o| self.selection.contains(&o.id))
            .cloned()
            .collect()
    }
}

/// The frame around what is selected: an object's own, or an upright one around several.
pub fn frame(objects: &[Arc<Object>]) -> Option<Frame> {
    match objects {
        [] => None,
        [one] => Some(one.frame),
        _ => bounds(objects).map(Frame::around),
    }
}

fn bounds(objects: &[Arc<Object>]) -> Option<[f64; 4]> {
    objects.iter().map(|o| o.frame.bounds(0.0)).reduce(join)
}

pub fn place(c: &Canvas) -> Place {
    let selected = c.selected();
    let Some(frame) = frame(&selected) else {
        return Place::default();
    };
    let tenth = |v: f64| (v * 10.0).round() / 10.0;
    Place {
        count: selected.len(),
        x: tenth(frame.center[0] - frame.size[0] / 2.0),
        y: tenth(frame.center[1] - frame.size[1] / 2.0),
        w: tenth(frame.size[0]),
        h: tenth(frame.size[1]),
        angle: degrees(frame.angle),
    }
}

/// Moves, scales or turns the selection to a typed value.
pub fn put(c: &mut Canvas, field: &Field, value: &Value) {
    let selected = c.selected();
    let Some(from) = frame(&selected) else {
        return;
    };
    let old = place(c);
    let mut tools = Tools {
        place: old,
        ..Tools::default()
    };
    field.put(&mut tools, value);
    let new = tools.place;
    let mut size = [
        if new.w == old.w { from.size[0] } else { new.w },
        if new.h == old.h { from.size[1] } else { new.h },
    ];
    if c.kit.now.select.aspect && size != from.size {
        let i = usize::from(size[0] == from.size[0]);
        let by = size[i] / from.size[i].max(1e-9);
        size = from.size.map(|v| v * by);
    }
    // The top left corner stays where it is, and turning goes around the middle.
    let corner = [0, 1].map(|i| from.center[i] - from.size[i] / 2.0);
    let to = Frame {
        center: [0, 1].map(|i| corner[i] + size[i] / 2.0 + [new.x - old.x, new.y - old.y][i]),
        size,
        ..from
    };
    let turn = (new.angle - old.angle).to_radians();
    let ids = free(&selected);
    let list = change(c.objects(), &ids, |o| {
        if size != from.size {
            stretch(
                o,
                &from,
                &to,
                [size[0] != from.size[0], size[1] != from.size[1]],
            );
        } else {
            for i in 0..2 {
                o.frame.center[i] += to.center[i] - from.center[i];
            }
        }
        turn_around(o, to.center, turn);
    });
    c.try_objects(list);
}

/// Ids of what is not locked.
fn free(objects: &[Arc<Object>]) -> Vec<u64> {
    objects.iter().filter(|o| !o.locked).map(|o| o.id).collect()
}

fn change(list: &[Arc<Object>], ids: &[u64], by: impl Fn(&mut Object)) -> List {
    list.iter()
        .map(|o| {
            if ids.contains(&o.id) {
                o.with(&by)
            } else {
                o.clone()
            }
        })
        .collect()
}

/// The topmost object at a world point that the filter lets through.
fn hit(c: &Canvas, at: [f64; 2]) -> Option<Arc<Object>> {
    let slack = 5.0 / c.zoom();
    c.near(at, slack)
        .find(|o| c.reaches(o) && c.kit.now.select.on.takes(o) && o.hit(at, slack))
        .cloned()
}

/// The topmost object that shows at a world point, whatever the Selector is set to pick.
pub fn top(c: &Canvas, at: [f64; 2]) -> Option<Arc<Object>> {
    let slack = 5.0 / c.zoom();
    c.near(at, slack)
        .find(|o| c.reaches(o) && o.shows(at, slack))
        .cloned()
}

/// Everything that is selected together with an object.
fn unit(c: &Canvas, object: &Object) -> Vec<u64> {
    match object.group {
        None => vec![object.id],
        Some(group) => c
            .objects()
            .iter()
            .filter(|o| o.group == Some(group) && c.reaches(o))
            .map(|o| o.id)
            .collect(),
    }
}

fn combined(base: &[u64], new: &[u64], how: Combine) -> Vec<u64> {
    let kept = |keep: bool| {
        base.iter()
            .copied()
            .filter(move |id| new.contains(id) == keep)
    };
    match how {
        Combine::Replace => new.to_vec(),
        Combine::Add => base
            .iter()
            .chain(new.iter().filter(|id| !base.contains(id)))
            .copied()
            .collect(),
        Combine::Subtract => kept(false).collect(),
        Combine::Intersect => kept(true).collect(),
    }
}

pub fn drag(c: &mut Canvas, d: &Drag, tx: &mut Tx) {
    let at = c.world([d.x, d.y]);
    let mods = tx.mods();
    match d.phase {
        Phase::Down => {
            c.finish_editing();
            if d.clicks == 2 && enter(c, at, tx) {
                return;
            }
            press(c, at, mods);
        }
        Phase::Move => {
            let zoom = c.zoom();
            if let super::Work::Select(work) = &mut c.work {
                work.at = at;
                work.moved |= (at[0] - work.from[0]).hypot(at[1] - work.from[1]) * zoom > SLOP;
                if let Act::Area { path, .. } = &mut work.act {
                    path.push(at);
                }
            }
            step(c, mods);
        }
        Phase::Up => {
            c.guides.clear();
            if d.escaped() || d.cancelled() && d.touch() {
                if let super::Work::Select(Work {
                    act: Act::Area { base, .. },
                    ..
                }) = std::mem::take(&mut c.work)
                {
                    c.selection = base;
                }
                c.drop_objects();
                return;
            }
            let still = matches!(&c.work, super::Work::Select(work) if !work.moved);
            // A click on what was selected already.
            let again = matches!(&c.work, super::Work::Select(Work {
                act: Act::Move { click: Some(ids), .. },
                moved: false,
                ..
            }) if *ids == c.selection);
            settle(c);
            if still && mods.cmd {
                link::click(c, [d.x, d.y], tx);
            } else if again && !mods.shift {
                mind_map::again(c, tx);
            }
        }
    }
}

/// A double click: words are typed in, and a group gives up the one under the pointer.
fn enter(c: &mut Canvas, at: [f64; 2], tx: &mut Tx) -> bool {
    let Some(object) = hit(c, at).or_else(|| {
        // An empty shape is only its outline, but its middle is where one would write.
        c.selected().into_iter().find(|o| o.frame.contains(at, 0.0))
    }) else {
        return false;
    };
    if object.group.is_some() && c.selection.len() > 1 {
        c.selection = vec![object.id];
        return true;
    }
    if image::croppable(&object) {
        image::start_crop(c, object.id);
        return true;
    }
    if object.locked || !text::writable(&object) {
        return false;
    }
    if matches!(object.body, Body::Data(_)) {
        data::enter(c, object.id, Some(at), tx);
        return true;
    }
    text::edit(c, object.id, tx);
    true
}

fn press(c: &mut Canvas, at: [f64; 2], mods: Mods) {
    let before = c.objects().to_vec();
    let work = |act| {
        super::Work::Select(Work {
            act,
            from: at,
            at,
            moved: false,
            before,
        })
    };
    let selected = c.selected();
    if let Some(grip) = grip_at(c, at)
        && let Some(frame) = frame(&selected)
    {
        c.work = work(Act::Grip { grip, frame });
        return;
    }
    let how = if mods.shift {
        Combine::Add
    } else {
        c.kit.now.select.combine
    };
    if let Some(object) = hit(c, at) {
        let unit = if mods.cmd {
            vec![object.id]
        } else {
            unit(c, &object)
        };
        let had = c.selection.contains(&object.id);
        // A second click on one of several picks it, and with Shift lets go of it.
        let click = match (had, how) {
            (true, Combine::Add) if mods.shift => {
                Some(combined(&c.selection, &unit, Combine::Subtract))
            }
            (true, Combine::Replace) => Some(unit.clone()),
            _ => None,
        };
        if !had || how == Combine::Subtract || how == Combine::Intersect {
            c.selection = combined(&c.selection, &unit, how);
        }
        let rect = bounds(&c.selected()).unwrap_or_default();
        c.work = work(Act::Move {
            rect,
            click,
            copied: false,
        });
        return;
    }
    let on = |o: &Arc<Object>| o.frame.contains(at, 0.0);
    if how == Combine::Replace
        && !mods.shift
        && (selected.iter().any(on)
            || selected.len() > 1 && frame(&selected).is_some_and(|f| f.contains(at, 0.0)))
    {
        let rect = bounds(&selected).unwrap_or_default();
        c.work = work(Act::Move {
            rect,
            click: Some(Vec::new()),
            copied: false,
        });
        return;
    }
    let base = std::mem::take(&mut c.selection);
    c.work = work(Act::Area {
        path: vec![at],
        base: base.clone(),
        how,
    });
    if how != Combine::Replace {
        c.selection = base;
    }
}

/// Lays the page out for where the pointer is now. Also runs when Shift, Alt or Ctrl change.
pub fn step(c: &mut Canvas, mods: Mods) {
    let super::Work::Select(mut work) = std::mem::take(&mut c.work) else {
        return;
    };
    if work.moved {
        match &mut work.act {
            Act::Area { path, base, how } => {
                let set = &c.kit.now.select;
                let region = area(set.region, work.from, path);
                let mut new: Vec<u64> = Vec::new();
                for o in c.objects() {
                    if !o.locked && c.reaches(o) && set.on.takes(o) && inside(o, &region, set.reach)
                    {
                        new.extend(unit(c, o));
                    }
                }
                let mut seen = HashSet::new();
                new.retain(|id| seen.insert(*id));
                c.selection = combined(base, &new, *how);
            }
            Act::Move { rect, copied, .. } => {
                if mods.alt && !*copied {
                    // The copies move, the originals stay where they were.
                    let ids = mind_map::layout::along(&work.before, &c.selection);
                    let (list, ids) = copies(&work.before, &ids, [0.0; 2]);
                    (work.before, c.selection) = (list, ids);
                    *copied = true;
                }
                let mut by = [work.at[0] - work.from[0], work.at[1] - work.from[1]];
                if mods.shift {
                    by[usize::from(by[0].abs() > by[1].abs())] = 0.0;
                }
                let moved = [
                    rect[0] + by[0],
                    rect[1] + by[1],
                    rect[2] + by[0],
                    rect[3] + by[1],
                ];
                let own = free(&c.selected_in(&work.before));
                let ids = mind_map::layout::along(&work.before, &own);
                // A branch would catch on its own nodes, and goes where the map has it anyway.
                let snap = match ids.len() == own.len() {
                    true => snap(c, moved, [true; 2], mods),
                    false => [0.0; 2],
                };
                let by = [by[0] + snap[0], by[1] + snap[1]];
                let list = change(&work.before, &ids, |o| {
                    o.frame.center = [o.frame.center[0] + by[0], o.frame.center[1] + by[1]];
                    shape::detach(o, &ids);
                });
                c.try_objects(list);
            }
            Act::Grip { grip, frame } => {
                let list = gripped(c, *grip, frame, work.from, work.at, &work.before, mods);
                c.try_objects(list);
            }
        }
    }
    c.work = super::Work::Select(work);
}

impl Canvas {
    fn selected_in(&self, list: &[Arc<Object>]) -> List {
        list.iter()
            .filter(|o| self.selection.contains(&o.id))
            .cloned()
            .collect()
    }
}

/// Ends the gesture where it has got to.
pub fn settle(c: &mut Canvas) {
    let super::Work::Select(work) = std::mem::take(&mut c.work) else {
        return;
    };
    c.guides.clear();
    if let Act::Move { click, .. } = work.act {
        if !work.moved {
            c.selection = click.unwrap_or_else(|| std::mem::take(&mut c.selection));
        } else if let Some(on) = mind_map::target(c, work.at) {
            let list = mind_map::layout::hung(c.objects(), c.selection[0], on.id, work.at);
            c.try_objects(list);
        }
    }
    c.settle_objects();
}

pub fn select_all(c: &mut Canvas) {
    c.finish_work();
    let on = &c.kit.now.select.on;
    c.selection = c
        .objects()
        .iter()
        .filter(|o| !o.locked && c.reaches(o) && on.takes(o))
        .map(|o| o.id)
        .collect();
}

pub fn copy(c: &mut Canvas) -> bool {
    let selected = c.selected();
    if selected.is_empty() {
        return false;
    }
    let ids = mind_map::layout::along(c.objects(), &c.selection);
    c.clipboard = c.objects().iter().filter(|o| ids.contains(&o.id)).cloned().collect();
    c.pasted = 0;
    true
}

/// Puts copies a little further each time, or in the middle of the window if they would be out
/// of sight.
pub fn paste(c: &mut Canvas) -> bool {
    let Some(rect) = bounds(&c.clipboard) else {
        return false;
    };
    c.finish_work();
    if c.barred() {
        return true;
    }
    c.pasted += 1;
    let by = f64::from(c.pasted) * 16.0 / c.zoom();
    let view = c.world_view();
    let moved = rect.map(|v| v + by);
    let by = if crate::object::frame::overlap(moved, view) {
        [by; 2]
    } else {
        [0, 1].map(|i| (view[i] + view[i + 2] - rect[i] - rect[i + 2]) / 2.0)
    };
    let mut new = duplicates(&c.clipboard, by);
    for object in &mut new {
        Arc::make_mut(object).layer = c.stack().active;
    }
    c.selection = new.iter().map(|o| o.id).collect();
    let list = c.objects().iter().cloned().chain(new).collect();
    c.commit_objects(list);
    true
}

#[cfg(test)]
mod tests;
