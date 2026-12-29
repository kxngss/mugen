//! What presses, keys and drags on the rows of the layers panel do.

use super::NAME;
use super::ROW;
use super::placement::{fold, shown, spot};
use super::rows::blocks;
use super::settle;
use super::sized;
use crate::canvas::Canvas;
use crate::tools::Tool;
use rune::{Drag, Key, KeyEvent, Phase, TextEdit, Tx};

/// Points a press travels before it becomes a drag.
pub(super) const SLOP: f32 = 4.0;

/// A layer held by a drag: its place in the list, how far the pointer is from where it took hold,
/// and where it would land.
pub(super) struct Lift {
    pub(super) id: u64,
    pub(super) from: usize,
    pointer: f32,
    scroll: f32,
    pub(super) to: usize,
}

impl Lift {
    pub(super) fn dy(&self, scroll: f32) -> f32 {
        self.pointer + scroll - self.scroll
    }
}

pub(super) fn row_key(id: u64) -> String {
    format!("sheet-row-{id}")
}

pub(super) fn sheet_key(id: u64) -> String {
    format!("sheet-{id}")
}

/// Brings the active layer's row into view, after something else than the list made it active.
pub fn reveal(c: &Canvas, tx: &mut Tx) {
    if !c.layers.folded {
        tx.scroll_into_view(row_key(c.stack().active));
    }
}

/// Whether the active layer can be renamed: its row has to be there.
pub fn can_rename(c: &Canvas) -> bool {
    shown() && !c.calm.focus
}

/// Puts the active layer's name into a field.
pub fn rename(c: &mut Canvas, tx: &mut Tx) {
    settle(c);
    c.layers.menu = None;
    if c.layers.folded {
        fold(c, false, tx);
    }
    if spot(c, c.viewport()).is_none_or(|spot| spot.small) {
        return;
    }
    let layer = c.stack().active();
    let (id, name) = (layer.id, layer.name.clone());
    c.layers.draft = TextEdit::new(name);
    c.layers.draft.anchor = 0;
    c.layers.rename = Some(id);
    tx.focus_when_shown(NAME, true);
}

/// A press on a layer: with Ctrl it is marked as well, with Shift all up to it are.
pub(super) fn press(c: &mut Canvas, id: u64, tx: &mut Tx) {
    settle(c);
    // Its true colours, now that it is found.
    c.layers.over = None;
    let mods = tx.mods();
    let active = c.stack().active;
    if mods.cmd {
        if id != active {
            match c.layers.picked.iter().position(|other| *other == id) {
                Some(at) => drop(c.layers.picked.remove(at)),
                None => c.layers.picked.push(id),
            }
        } else if let Some(next) = c.layers.picked.pop() {
            c.set_layer(next);
        }
    } else if mods.shift {
        let stack = c.stack();
        if let (Some(a), Some(b)) = (stack.at(active), stack.at(id)) {
            let between = &stack.all[a.min(b)..=a.max(b)];
            c.layers.picked = between
                .iter()
                .map(|l| l.id)
                .filter(|l| *l != active)
                .collect();
        }
    } else {
        c.layers.picked.clear();
        c.set_layer(id);
    }
}

/// Puts something into a list, or takes it out if it is there.
pub(super) fn toggle<T: PartialEq>(all: &mut Vec<T>, one: T) {
    match all.iter().position(|other| *other == one) {
        Some(at) => drop(all.remove(at)),
        None => all.push(one),
    }
}

/// Shows or hides a layer. With Alt it is the only one to show, or again one of all.
pub(super) fn look(c: &mut Canvas, id: u64, tx: &mut Tx) {
    if tx.mods().alt {
        let only = c.solo() && c.stack().active == id;
        c.set_layer(id);
        c.set_solo(!only);
    } else {
        crate::pages::layers::change(c, id, |layer| layer.hidden = !layer.hidden);
    }
}

/// Moves a layer to a place in the list, counted from the top. Those picked with it go along.
fn land(c: &mut Canvas, id: u64, to: usize, tx: &mut Tx) {
    let mut order: Vec<u64> = c.stack().all.iter().rev().map(|layer| layer.id).collect();
    let Some(from) = order.iter().position(|other| *other == id) else {
        return;
    };
    let to = to.min(order.len() - 1);
    if from == to {
        return;
    }
    order.remove(from);
    order.insert(to, id);
    let picked = crate::pages::layers::picked(c);
    let going = if picked.contains(&id) {
        picked
    } else {
        vec![id]
    };
    let under = &order[to + 1..];
    let under = under.iter().filter(|other| !going.contains(other)).count();
    crate::pages::layers::reorder(c, &going, under);
    tx.scroll_into_view(row_key(id));
}

/// Moves the active layer up or down by one.
pub fn shift(c: &mut Canvas, up: bool, tx: &mut Tx) {
    let id = c.stack().active;
    if let Some(at) = c.stack().at(id) {
        let from = c.stack().all.len() - 1 - at;
        if let Some(to) = from.checked_add_signed(if up { -1 } else { 1 }) {
            land(c, id, to, tx);
        }
    }
}

/// Finds where the lifted layer would land from the pointer and the scroll: past every other one
/// whose middle its edge has passed.
pub(super) fn follow(c: &mut Canvas) {
    let blocks = blocks(c);
    let scroll = c.layers.scroll;
    let row = sized(c, ROW);
    let Some(lift) = &mut c.layers.lift else {
        return;
    };
    let top = |i: usize| blocks[..i].iter().map(|(_, h)| h).sum::<f32>();
    let start = top(lift.from) + lift.dy(scroll);
    let end = start + blocks.get(lift.from).map_or(row, |(_, h)| *h);
    let middle = |i: usize| top(i) + blocks[i].1 / 2.0;
    let over = (0..lift.from).filter(|i| start < middle(*i)).count();
    let under = (lift.from + 1..blocks.len()).filter(|i| end > middle(*i));
    lift.to = lift.from - over + under.count();
}

/// A layer's drag: still a press inside the slop, then a lift that lands where it is dropped.
pub(super) fn lift(c: &mut Canvas, id: u64, d: &mut Drag, tx: &mut Tx) {
    if d.touch() {
        return;
    }
    let place = c.stack().at(id);
    let Some(from) = place.map(|at| c.stack().all.len() - 1 - at) else {
        return;
    };
    match d.phase {
        Phase::Down => c.layers.lift = None,
        Phase::Move => {
            if c.layers.lift.is_none() && d.dy.abs() <= SLOP {
                return;
            }
            let scroll = c.layers.scroll;
            c.layers.over = None;
            let lift = c.layers.lift.get_or_insert(Lift {
                id,
                from,
                pointer: 0.0,
                scroll,
                to: from,
            });
            lift.pointer = d.dy;
            follow(c);
            tx.animated();
        }
        Phase::Up => {
            if let Some(lift) = &mut c.layers.lift {
                lift.pointer = d.dy;
                follow(c);
            }
            if let Some(lift) = c.layers.lift.take()
                && !d.cancelled()
            {
                land(c, lift.id, lift.to, tx);
            }
        }
    }
}

/// Keys on a layer's row: the arrows go through the list and fold it, with Alt they move the layer.
pub(super) fn row_keys(c: &mut Canvas, id: u64, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if c.layers.lifting() {
        return true;
    }
    let unfolded = c.layers.unfolded.contains(&id);
    match ev.key {
        Key::Up | Key::Down if ev.mods.alt => {
            c.set_layer(id);
            shift(c, ev.key == Key::Up, tx);
        }
        Key::Right if !unfolded => toggle(&mut c.layers.unfolded, id),
        Key::Left if unfolded => toggle(&mut c.layers.unfolded, id),
        Key::Function(2) => {
            c.set_layer(id);
            rename(c, tx);
        }
        Key::Delete => {
            c.set_layer(id);
            crate::pages::layers::delete(c);
            tx.focus(sheet_key(c.stack().active), tx.focus_visible());
        }
        _ => return false,
    }
    true
}

/// A press on an object in the list selects it, and brings it into view if it is not.
pub(super) fn select(c: &mut Canvas, id: u64, tx: &mut Tx) {
    settle(c);
    let Some(object) = c.objects().iter().find(|o| o.id == id).cloned() else {
        return;
    };
    if !c.reaches(&object) {
        let layer = c.stack().get(object.layer);
        let name = layer.map_or_else(String::new, |layer| layer.name.clone());
        let words = if layer.is_some_and(|layer| layer.locked) {
            tr!(
                "layers.panel.name_is_locked_unlock_it_to_select",
                name = name
            )
        } else {
            tr!("layers.panel.name_is_hidden_show_it_to_select", name = name)
        };
        c.say(words);
        return;
    }
    c.finish_work();
    let more = tx.mods().cmd || tx.mods().shift;
    let mut held = std::mem::take(&mut c.selection);
    c.set_tool(Tool::Select);
    match held.iter().position(|other| *other == id) {
        Some(at) if more => drop(held.remove(at)),
        _ if more => held.push(id),
        _ => held = vec![id],
    }
    c.selection = held;
    c.layers.over = None;
    if !c.board_view().shows(object.bounds()) {
        c.look_at(object.bounds());
    }
}
