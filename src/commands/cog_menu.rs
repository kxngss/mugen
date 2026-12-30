//! The menu that comes out of the toolbar's cogwheel. Its entries are in groups, whose own menus
//! open beside it, and groups can hold others.

pub(crate) mod entries;

use crate::canvas::Canvas;
use crate::commands::key_bindings;
use crate::file::prompts::back_to_button;
use crate::interface::icons::line_icon;
use crate::interface::layout::Edge;
use crate::interface::menu_parts::{menu_item, menu_surface};
use crate::interface::panel_controls::{CHEVRON, off};
use crate::interface::theme::Theme;
use entries::{Entry, MENU};
use rune::{Align, El, HasPopup, Key, KeyEvent, Mods, PointerEvent, Side, TextStyle, Tx, el, text};
use std::f32::consts::FRAC_PI_2;
use std::time::Duration;

/// Room between the menu and the bar, and between a menu and one that opens from it.
const APART: f32 = 9.0;
const BESIDE: f32 = 4.0;
/// What a menu has around its rows, and how tall those are.
const PAD: f32 = 4.0;
const ROW: f32 = 30.0;
/// How wide menus are, from the first on, and what stays free at the sides of the window.
const WIDE: [f32; 3] = [206.0, 172.0, 206.0];
const EDGE: f32 = 8.0;
/// Seconds a pointer on its way to an open group may rest on another row.
const GRACE: f64 = 0.2;
/// How far it may stray from the straight way there, in points: at the start, and at the end.
const STRAY: [f32; 2] = [4.0, 8.0];

type Icon = &'static [&'static str];

use entries::Does::{Act, Open};

/// Which groups are open, and how the pointer goes about it.
#[derive(Default)]
pub struct Walk {
    /// The open group in the menu, the one in that, and so on, each by its place.
    open: Vec<usize>,
    /// Those that are open next, going by where the pointer is.
    over: Vec<usize>,
    at: Option<[f32; 2]>,
    /// The clock until which the pointer counts as on its way to an open group.
    until: f64,
    /// Where the menus are in the window, the first one first.
    places: Vec<[f32; 4]>,
}

impl Walk {
    fn show(&mut self, open: Vec<usize>) {
        self.over.clone_from(&open);
        (self.open, self.until) = (open, 0.0);
    }

    /// The row of the group that is open at `level`.
    fn group(&self, level: usize) -> Option<&'static Entry> {
        Some(&entries(&self.open[..level])[*self.open.get(level)?])
    }

    /// The menu `level` groups in.
    fn menu(&self, level: usize) -> &'static str {
        match level.checked_sub(1).and_then(|l| self.group(l)) {
            Some(Entry {
                does: Open(menu, _),
                ..
            }) => menu,
            _ => "app-menu",
        }
    }
}

/// What is in the menu that this way leads to.
fn entries(way: &[usize]) -> &'static [Entry] {
    way.iter().fold(&MENU[..], |all, i| match &all[*i].does {
        Open(_, inside) => inside,
        Act(..) => &[],
    })
}

pub fn toggle(c: &mut Canvas, tx: &mut Tx) {
    if c.file.asks() {
        return;
    }
    c.file.menu = !c.file.menu;
    if c.file.menu {
        c.file.walk = Walk::default();
        tx.focus_when_shown(MENU[0].key, tx.focus_visible());
    }
}

/// Whether a step of the pointer brings it closer to a box beside it, without leaving the triangle
/// between where it was and the near side of that box. `None` if it only went up or down.
fn nears(from: [f32; 2], to: [f32; 2], [l, t, w, h]: [f32; 4]) -> Option<bool> {
    let (way, side) = if l + w / 2.0 > from[0] {
        (1.0, l)
    } else {
        (-1.0, l + w)
    };
    // From between its sides, the pointer is leaving it and not on its way to it.
    if (l..=l + w).contains(&from[0]) {
        return Some(false);
    }
    let step = (to[0] - from[0]) * way;
    if step == 0.0 {
        return None;
    }
    let [near, far] = STRAY;
    let share = (step + near) / ((side - from[0]) * way + near).max(1.0);
    let (up, down) = (t - far - from[1], t + h + far - from[1]);
    Some(step > 0.0 && (up * share..=down * share).contains(&(to[1] - from[1])))
}

/// Takes note of where the pointer is in the menu at `level`. `step` acts on it.
fn follow(c: &mut Canvas, level: usize, ev: PointerEvent, tx: &mut Tx) {
    let walk = &mut c.file.walk;
    // A menu on its way out still feels the pointer.
    if walk.open.len() < level {
        return;
    }
    let to = [ev.window_x, ev.window_y];
    let beside = walk.places.get(level + 1).copied();
    if let (Some(from), Some(place)) = (walk.at.replace(to), beside)
        && walk.open.len() > level
    {
        match nears(from, to, place) {
            Some(true) => walk.until = tx.clock() + GRACE,
            Some(false) => walk.until = 0.0,
            None => {}
        }
    }
    // It got here across a row that would have closed this menu.
    if !walk.over.starts_with(&walk.open[..level]) {
        walk.over.clone_from(&walk.open);
    }
}

/// Runs each frame: opens the group the pointer is on, unless it only crosses it on its way to the
/// entries of another.
pub fn step(c: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    let walk = &mut c.file.walk;
    if !c.file.menu || walk.over == walk.open {
        return false;
    }
    if clock < walk.until {
        tx.wake_after(Duration::from_secs_f64(walk.until - clock));
        return false;
    }
    // The keyboard goes on from the group that opens, or else from the one that closes.
    let same = walk.open.iter().zip(&walk.over).take_while(|(a, b)| a == b);
    let level = same.count();
    let closes = walk.group(level);
    walk.show(walk.over.clone());
    if let Some(row) = walk.group(level).or(closes) {
        tx.focus(row.key, tx.focus_visible());
    }
    true
}

/// The keys that go in and out of the groups. All others are for whoever asks.
pub fn press(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.mods != Mods::NONE {
        return false;
    }
    let walk = &mut c.file.walk;
    let deepest = walk.open.len();
    let level = (1..=deepest).rev().find(|l| tx.focus_within(walk.menu(*l)));
    let level = level.unwrap_or(0);
    let enters = ev.key == Key::Right || ev.key == Key::Enter || ev.key == Key::Text(" ".into());
    let on = entries(&walk.open[..level])
        .iter()
        .position(|it| tx.focused() == Some(it.key) && matches!(it.does, Open(..)));
    match (&ev.key, on) {
        (_, Some(i)) if enters => {
            let mut way = walk.open[..level].to_vec();
            way.push(i);
            let inside = entries(&way);
            walk.show(way);
            if let Some(first) = inside.iter().find(|it| it.shows() && !idle(it, c)) {
                tx.focus_when_shown(first.key, true);
            }
            true
        }
        (key, _) if (*key == Key::Left || *key == Key::Escape) && deepest > 0 => {
            let row = walk.group(deepest - 1);
            walk.show(walk.open[..deepest - 1].to_vec());
            if let Some(row) = row {
                tx.focus(row.key, level == deepest || tx.focus_visible());
            }
            true
        }
        (Key::Up | Key::Down | Key::Home | Key::End, _) if level < deepest => {
            // The rows themselves move the keyboard.
            walk.show(walk.open[..level].to_vec());
            false
        }
        _ => false,
    }
}

pub fn idle(entry: &Entry, c: &Canvas) -> bool {
    matches!(entry.does, Act(_, idle) if idle(c))
}

pub fn view(c: &Canvas) -> Vec<El> {
    if !c.file.menu {
        return Vec::new();
    }
    let levels = 0..=c.file.walk.open.len();
    levels.map(|level| menu(c, level)).collect()
}

/// What the menu of a group goes beside.
fn beside(group: &Entry) -> String {
    format!("{}-beside", group.key)
}

fn menu(c: &Canvas, level: usize) -> El {
    let t = c.theme();
    let walk = &c.file.walk;
    let group = level.checked_sub(1).and_then(|l| walk.group(l));
    // Those that are off keep their places, which the open groups are known by.
    let rows = || (entries(&walk.open[..level]).iter().enumerate()).filter(|(_, it)| it.shows());
    let wide = rows()
        .map(|(_, entry)| {
            let shortcut = entry.command.map_or(14.0, |command| {
                crate::interface::i18n::width(&key_bindings::caps(command).join("+"), 12.0)
            });
            66.0 + crate::interface::i18n::width(crate::interface::i18n::label(entry.name), 13.0) + shortcut
        })
        .fold(WIDE[level.min(WIDE.len() - 1)], f32::max)
        .min((c.viewport().0 - EDGE * 2.0).max(0.0));
    let menu = menu_surface(
        walk.menu(level),
        group.map_or(tr!("toolbar.menu"), |it| crate::interface::i18n::label(it.name)),
        t,
    )
    .w(wide)
    .on_layout(move |c: &mut Canvas, place| {
        let places = &mut c.file.walk.places;
        places.resize(places.len().max(level + 1), [0.0; 4]);
        places[level] = place;
    })
    .on_pointer_move_local(move |c: &mut Canvas, ev, tx| follow(c, level, ev, tx))
    .children(rows().map(|(i, entry)| row(c, level, i, entry, wide, t)));
    let Some(group) = group else {
        // Next to the cogwheel.
        return menu
            .modal(true, |c: &mut Canvas| c.file.menu = false)
            .anchored_fit("toolbar-surface", Edge::now().inner(), Align::End, APART);
    };
    let place = |l: usize| walk.places.get(l).copied().unwrap_or_default();
    let [x, _, w, _] = place(level - 1);
    let (left, right) = (x - EDGE, c.viewport().0 - EDGE - x - w);
    // On in the direction of the one before, if there is room. Rune looks at the other side too.
    let back = level > 1 && x < place(level - 2)[0];
    // With no room on either side it lies over part of that menu, and leaves the rest in reach.
    let (back, gap) = if left.max(right) >= wide + BESIDE {
        (back, BESIDE)
    } else {
        (left > right, left.max(right) - wide)
    };
    let side = if back { Side::Left } else { Side::Right };
    menu.anchored(beside(group), side, Align::Start, gap)
}

fn row(c: &Canvas, level: usize, i: usize, entry: &'static Entry, wide: f32, t: &Theme) -> El {
    let row = menu_item(
        entry.key,
        crate::interface::i18n::label(entry.name),
        (t.ink, t.icon),
        entry.icon,
        t,
    );
    match entry.does {
        Open(..) => {
            let on = c.file.walk.open.get(level) == Some(&i);
            let row = row
                .has_popup(HasPopup::Menu)
                .expanded(on)
                .child(line_icon(CHEVRON, 14.0, t.quiet).rotate(-FRAC_PI_2))
                // Its menu goes beside this, so that the rows there are level with it.
                .child(
                    el().key(beside(entry))
                        .absolute(-PAD, -PAD)
                        .size(wide, ROW + 2.0 * PAD),
                )
                .on_pointer_move_local(move |c: &mut Canvas, _, _| {
                    let over = &mut c.file.walk.over;
                    if over.get(level) != Some(&i) {
                        over.truncate(level);
                        over.push(i);
                    }
                })
                .on_press(move |c: &mut Canvas, _: &mut Tx| {
                    let mut way = c.file.walk.open[..level].to_vec();
                    way.push(i);
                    c.file.walk.show(way);
                });
            if on {
                row.fill(t.highlight.alpha(0.085))
            } else {
                row
            }
        }
        Act(act, _) => {
            let keys = entry.command.map(|command| {
                text(key_bindings::caps(command).join("+"))
                    .font(TextStyle::new(12.0, 450.0))
                    .color(t.readout.alpha(0.5))
            });
            let row = row
                .children(keys)
                .on_pointer_move_local(move |c: &mut Canvas, _, _| c.file.walk.over.truncate(level))
                .on_press(move |c: &mut Canvas, tx: &mut Tx| {
                    c.file.menu = false;
                    // Unless the entry takes the keyboard elsewhere.
                    back_to_button(tx);
                    act(c, tx);
                });
            off(row, idle(entry, c))
        }
    }
}

#[cfg(test)]
mod tests;
