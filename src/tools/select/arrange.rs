//! What can be done with a selection from its menu: aligning, spreading, stacking, grouping,
//! copying and the like.

use super::List;
use super::bounds;
use super::change;
use super::frame;
use super::free;
use super::transform::mirror;
use crate::app::features::owners::Owned;
use crate::canvas::Canvas;
use crate::commands::key_bindings::{self, Command};
use crate::object::{Body, Guard, Object, shape};
use crate::tools::{convert_speech, copy_style, hide_objects, image, link, mind_map};
use std::collections::HashMap;
use std::sync::Arc;

/// `list` with copies of `ids` on top, and the copies' ids. Groups and attached lines among the
/// copies hold together as the originals do.
pub(super) fn copies(list: &[Arc<Object>], ids: &[u64], by: [f64; 2]) -> (List, Vec<u64>) {
    let picked: List = list
        .iter()
        .filter(|o| ids.contains(&o.id) && o.guard != Guard::Cover)
        .cloned()
        .collect();
    let new = duplicates(&picked, by);
    let ids = new.iter().map(|o| o.id).collect();
    (list.iter().cloned().chain(new).collect(), ids)
}

/// Copies of objects, as many as there are. Nobody has the notes that covers stand in for, so
/// whoever calls this leaves those out.
pub fn duplicates(objects: &[Arc<Object>], by: [f64; 2]) -> List {
    let mut groups = HashMap::new();
    let mut veils = HashMap::new();
    let mut ids = HashMap::new();
    let mut new: Vec<Object> = objects
        .iter()
        .map(|o| {
            let mut copy = o.copy();
            ids.insert(o.id, copy.id);
            copy.group = o
                .group
                .map(|g| *groups.entry(g).or_insert_with(crate::object::fresh));
            // A copy has a marker of its own.
            if let Some(veil) = &mut copy.veil {
                veil.set = *veils.entry(veil.set).or_insert_with(crate::object::fresh);
            }
            copy.locked = false;
            for i in 0..2 {
                copy.frame.center[i] += by[i];
            }
            copy
        })
        .collect();
    for copy in &mut new {
        shape::remap(copy, &ids);
    }
    new.into_iter().map(Arc::new).collect()
}

/// What can be done to a selection with a button or a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
    SpreadX,
    SpreadY,
    Front,
    Forward,
    Backward,
    Back,
    FlipX,
    FlipY,
    Group,
    Ungroup,
    Lock,
    /// Locks it so that only whoever shares the board can change or unlock it.
    LockGuests,
    Crop,
    /// Writes down what is said in a recording.
    Write,
    /// Reads text aloud, into a recording.
    Read,
    Link,
    CopyLook,
    GiveLook,
    /// Hides it behind a marker.
    Hide,
    Duplicate,
    Delete,
}

impl Action {
    pub const ALL: [Self; 27] = [
        Self::Left,
        Self::Center,
        Self::Right,
        Self::Top,
        Self::Middle,
        Self::Bottom,
        Self::SpreadX,
        Self::SpreadY,
        Self::Front,
        Self::Forward,
        Self::Backward,
        Self::Back,
        Self::FlipX,
        Self::FlipY,
        Self::Group,
        Self::Ungroup,
        Self::Lock,
        Self::LockGuests,
        Self::Crop,
        Self::Write,
        Self::Read,
        Self::Link,
        Self::CopyLook,
        Self::GiveLook,
        Self::Hide,
        Self::Duplicate,
        Self::Delete,
    ];

    pub fn name(self, c: &Canvas) -> &'static str {
        match self {
            Self::Left => tr!("tools.data.align_left"),
            Self::Center => tr!("tools.select.align_centres"),
            Self::Right => tr!("tools.data.align_right"),
            Self::Top => tr!("tools.select.align_top"),
            Self::Middle => tr!("tools.select.align_middles"),
            Self::Bottom => tr!("tools.select.align_bottom"),
            Self::SpreadX => tr!("tools.select.space_evenly_across"),
            Self::SpreadY => tr!("tools.select.space_evenly_down"),
            Self::Front => tr!("settings.keys.bring_to_front"),
            Self::Forward => tr!("settings.keys.bring_forward"),
            Self::Backward => tr!("settings.keys.send_backward"),
            Self::Back => tr!("settings.keys.send_to_back"),
            Self::FlipX => tr!("settings.keys.flip_across"),
            Self::FlipY => tr!("settings.keys.flip_down"),
            Self::Group => tr!("settings.keys.group"),
            Self::Ungroup => tr!("settings.keys.ungroup"),
            Self::Lock if c.selected().iter().any(|o| o.locked) => tr!("layers.panel.unlock"),
            Self::Lock => tr!("layers.panel.lock"),
            Self::LockGuests if c.selected().iter().any(|o| o.guard == Guard::Host) => {
                tr!("together.unlock_for_guests")
            }
            Self::LockGuests => tr!("together.lock_for_guests"),
            Self::Crop => tr!("tools.crop"),
            Self::Write => tr!("tools.select.convert_to_text"),
            Self::Read => tr!("tools.select.convert_to_audio"),
            Self::Link => tr!("settings.keys.add_or_edit_a_link"),
            Self::CopyLook => tr!("settings.keys.copy_formatting"),
            Self::GiveLook => tr!("settings.keys.paste_formatting"),
            Self::Hide => tr!("settings.keys.hide_behind_a_marker"),
            Self::Duplicate => tr!("settings.keys.duplicate"),
            Self::Delete => tr!("common.delete"),
        }
    }

    /// The shortcut that does it, if there is one.
    pub fn command(self) -> Option<Command> {
        Some(match self {
            Self::Front => Command::Front,
            Self::Forward => Command::Forward,
            Self::Backward => Command::Backward,
            Self::Back => Command::Back,
            Self::FlipX => Command::FlipX,
            Self::FlipY => Command::FlipY,
            Self::Group => Command::Group,
            Self::Ungroup => Command::Ungroup,
            Self::Lock => Command::Lock,
            Self::Link => Command::Link,
            Self::CopyLook => Command::CopyLook,
            Self::GiveLook => Command::GiveLook,
            Self::Hide => Command::Hide,
            Self::Duplicate => Command::Duplicate,
            Self::Delete => Command::Delete,
            _ => return None,
        })
    }

    /// Its keys, for a tooltip.
    pub fn keys(self) -> Vec<String> {
        self.command().map(key_bindings::caps).unwrap_or_default()
    }

    /// Whether it is there at all. Alone on a board there are no guests.
    pub fn offered(self, c: &Canvas) -> bool {
        self.allowed() && (self != Self::LockGuests || crate::together::hosts(c))
    }

    /// Whether it would do anything now.
    pub fn works(self, c: &Canvas) -> bool {
        let selected = c.selected();
        let units = units(&selected).len();
        let any = !free(&selected).is_empty();
        match self {
            Self::Left | Self::Center | Self::Right | Self::Top | Self::Middle | Self::Bottom => {
                any && (units > 1 || c.paper().sheet().is_some())
            }
            Self::SpreadX | Self::SpreadY => any && units > 2,
            Self::Group => any && units > 1,
            Self::Ungroup => selected.iter().any(|o| o.group.is_some()),
            Self::Lock => !selected.is_empty(),
            Self::LockGuests => self.offered(c) && !selected.is_empty(),
            Self::Crop => matches!(&selected[..], [one] if image::croppable(one)),
            Self::Write => convert_speech::can_write(c),
            Self::Read => convert_speech::can_read(c),
            Self::Link => link::works(c),
            Self::CopyLook => !selected.is_empty(),
            Self::GiveLook => copy_style::can_give(c),
            Self::Hide => hide_objects::works(c),
            _ => any,
        }
    }

    pub fn run(self, c: &mut Canvas) {
        if !self.works(c) {
            return;
        }
        if self == Self::Link {
            // Selected words are only known while they are written.
            return link::open(c);
        }
        c.finish_work();
        match self {
            Self::Write => return convert_speech::write(c),
            Self::Read => return convert_speech::read(c),
            Self::CopyLook => return copy_style::copy(c),
            Self::GiveLook => return copy_style::give(c),
            Self::Hide => return hide_objects::hide(c),
            _ => {}
        }
        let selected = c.selected();
        if self == Self::Crop {
            image::start_crop(c, selected[0].id);
            return;
        }
        let list = c.objects().to_vec();
        let mut ids = free(&selected);
        if self == Self::Delete {
            ids = mind_map::layout::along(&list, &ids);
        }
        let next = match self {
            Self::Left | Self::Center | Self::Right => {
                align(c, &selected, 0, self as usize as f64 / 2.0)
            }
            Self::Top | Self::Middle | Self::Bottom => {
                align(c, &selected, 1, (self as usize - 3) as f64 / 2.0)
            }
            Self::SpreadX => spread(&list, &selected, 0),
            Self::SpreadY => spread(&list, &selected, 1),
            Self::Front | Self::Forward | Self::Backward | Self::Back => stack(&list, &ids, self),
            Self::FlipX | Self::FlipY => {
                let axis = usize::from(self == Self::FlipY);
                let middle = frame(&selected).unwrap_or(selected[0].frame).center;
                change(&list, &ids, |o| {
                    let single = selected.len() == 1;
                    o.frame.center[axis] = 2.0 * middle[axis] - o.frame.center[axis];
                    if !matches!(
                        o.body,
                        Body::Text(_) | Body::Math(_) | Body::Graph(_) | Body::Audio(_)
                    ) {
                        let angle = if single { o.frame.angle } else { 0.0 };
                        mirror(&mut o.frame, axis, angle);
                    }
                    shape::detach(o, &ids);
                })
            }
            Self::Group => {
                let group = crate::object::fresh();
                change(&list, &c.selection, |o| o.group = Some(group))
            }
            Self::Ungroup => change(&list, &c.selection, |o| o.group = None),
            Self::Lock => {
                let lock = !selected.iter().any(|o| o.locked);
                change(&list, &c.selection, |o| {
                    (o.locked, o.guard) = (lock, if lock { o.guard } else { Guard::None });
                })
            }
            Self::LockGuests => {
                let lock = !selected.iter().any(|o| o.guard == Guard::Host);
                let guard = if lock { Guard::Host } else { Guard::None };
                change(&list, &c.selection, |o| (o.locked, o.guard) = (lock, guard))
            }
            Self::Duplicate => {
                let by = 16.0 / c.zoom();
                let (list, new) = copies(&list, &mind_map::layout::along(&list, &c.selection), [by; 2]);
                c.selection = new;
                list
            }
            Self::Crop
            | Self::Write
            | Self::Read
            | Self::Link
            | Self::CopyLook
            | Self::GiveLook
            | Self::Hide => return,
            Self::Delete => {
                let heir = mind_map::heir(c);
                c.selection = heir.map_or_else(|| std::mem::take(&mut c.selection), |id| vec![id]);
                list.into_iter().filter(|o| !ids.contains(&o.id)).collect()
            }
        };
        c.commit_objects(next);
    }
}

/// The selection as what moves together: groups, and objects of their own.
fn units(selected: &[Arc<Object>]) -> Vec<List> {
    let mut units: Vec<List> = Vec::new();
    for o in selected {
        match units
            .iter_mut()
            .find(|u| o.group.is_some() && u[0].group == o.group)
        {
            Some(unit) => unit.push(o.clone()),
            None => units.push(vec![o.clone()]),
        }
    }
    units
}

/// Moves each unit along an axis by what `by` says.
fn shifted(list: &[Arc<Object>], moves: &[(List, f64)], axis: usize) -> List {
    let by: HashMap<u64, f64> = moves
        .iter()
        .flat_map(|(unit, by)| unit.iter().filter(|o| !o.locked).map(|o| (o.id, *by)))
        .collect();
    list.iter()
        .map(|o| match by.get(&o.id) {
            Some(by) if by.abs() > 1e-9 => o.with(|o| o.frame.center[axis] += by),
            _ => o.clone(),
        })
        .collect()
}

/// Lines the units up at `share` of the box around them, or one of them on the sheet.
fn align(c: &Canvas, selected: &[Arc<Object>], axis: usize, share: f64) -> List {
    let units = units(selected);
    let around = if units.len() > 1 {
        bounds(selected)
    } else {
        c.paper().sheet()
    };
    let Some(around) = around else {
        return c.objects().to_vec();
    };
    let at = |b: [f64; 4]| b[axis] + (b[axis + 2] - b[axis]) * share;
    let moves: Vec<_> = units
        .into_iter()
        .filter_map(|unit| {
            let by = at(around) - at(bounds(&unit)?);
            Some((unit, by))
        })
        .collect();
    shifted(c.objects(), &moves, axis)
}

/// Leaves the same room between neighbours, the outermost two staying put.
fn spread(list: &[Arc<Object>], selected: &[Arc<Object>], axis: usize) -> List {
    let mut units: Vec<(List, [f64; 4])> = units(selected)
        .into_iter()
        .filter_map(|unit| {
            let b = bounds(&unit)?;
            Some((unit, b))
        })
        .collect();
    units.sort_by(|a, b| (a.1[axis] + a.1[axis + 2]).total_cmp(&(b.1[axis] + b.1[axis + 2])));
    let (first, last) = (units[0].1, units[units.len() - 1].1);
    let taken: f64 = units.iter().map(|(_, b)| b[axis + 2] - b[axis]).sum();
    let gap = (last[axis + 2] - first[axis] - taken) / (units.len() - 1) as f64;
    let mut next = first[axis];
    let moves: Vec<_> = units
        .into_iter()
        .map(|(unit, b)| {
            let by = next - b[axis];
            next += b[axis + 2] - b[axis] + gap;
            (unit, by)
        })
        .collect();
    shifted(list, &moves, axis)
}

fn stack(list: &[Arc<Object>], ids: &[u64], how: Action) -> List {
    let mut list = list.to_vec();
    let picked = |o: &Arc<Object>| ids.contains(&o.id);
    match how {
        Action::Front | Action::Back => {
            let (mine, rest): (List, List) = list.into_iter().partition(picked);
            let (low, high) = if how == Action::Front {
                (rest, mine)
            } else {
                (mine, rest)
            };
            low.into_iter().chain(high).collect()
        }
        Action::Forward => {
            for i in (1..list.len()).rev() {
                if picked(&list[i - 1]) && !picked(&list[i]) {
                    list.swap(i - 1, i);
                }
            }
            list
        }
        _ => {
            for i in 1..list.len() {
                if picked(&list[i]) && !picked(&list[i - 1]) {
                    list.swap(i - 1, i);
                }
            }
            list
        }
    }
}
