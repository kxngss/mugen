//! The menu of a layer, with the menus for blending and merging that open beside it.

use super::DOWN;
use super::icon;
use super::opacity;
use super::restyle;
use super::row_input::sheet_key;
use super::settle;
use crate::app::features;
use crate::canvas::Canvas;
use crate::commands::key_bindings::{self, Command};
use crate::commands::shortcuts;
use crate::interface::icons::{Icon, line_icon};
use crate::interface::menu_parts::{menu_item, menu_surface};
use crate::interface::panel_controls::{CHECK, CHEVRON, LAYERS, hairline, off, pressable};
use crate::interface::surfaces::words;
use crate::interface::theme::Theme;
use crate::object::blend::Blend;
use crate::pages::layers::Merge;
use rune::{Align, El, HasPopup, Key, KeyEvent, Mods, Side, TextStyle, Tx, el, text};
use std::f32::consts::FRAC_PI_2;
use std::time::Duration;

/// Seconds a pointer on its way to an open menu may rest on another row.
const GRACE: f64 = 0.25;

/// How wide the menu of a layer is.
const MENU: f32 = 232.0;
// Lucide (ISC): droplet.
const DROP: Icon = &[
    "M12 22a7 7 0 0 0 7-7c0-2-1-3.9-3-5.5s-3.5-4-4-6.5c-.5 2.5-2 4.9-4 6.5C6 11.1 5 13 5 15a7 7 0 0 0 7 7z",
];

/// What opens beside the menu of a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Group {
    Blend,
    Merge,
}

impl Group {
    /// Its row in the menu, what its own menu goes beside, and that menu.
    fn keys(self) -> [&'static str; 3] {
        match self {
            Self::Blend => ["layer-blend", "layer-blend-beside", "layer-blends"],
            Self::Merge => ["layer-merge", "layer-merge-beside", "layer-merges"],
        }
    }
}

/// What can be done with a layer, at the pointer.
pub(crate) struct Menu {
    at: [f32; 2],
    pub(super) open: Option<Group>,
    /// What is open next, going by where the pointer is, and the clock until which that waits.
    over: Option<Group>,
    until: f64,
}

pub(super) fn open_menu(c: &mut Canvas, at: [f32; 2], tx: &mut Tx) {
    if c.layers.lifting() {
        return;
    }
    settle(c);
    c.layers.over = None;
    c.layers.menu = Some(Menu {
        at,
        open: None,
        over: None,
        until: 0.0,
    });
    let first = if c.stack().active().locked || !features::places::has("layer-opacity") {
        "layer-rename"
    } else {
        "layer-opacity"
    };
    tx.focus_when_shown(first, tx.focus_visible());
}

/// Takes note of what the pointer is on in the menus. `step` acts on it.
fn aim(c: &mut Canvas, over: Option<Group>, tx: &mut Tx) {
    let Some(menu) = &mut c.layers.menu else {
        return;
    };
    if menu.over != over {
        menu.over = over;
        // On the way to an open menu it may cross other rows.
        let wait = if menu.open.is_some() { GRACE } else { 0.0 };
        menu.until = tx.clock() + wait;
        tx.wake_after(Duration::from_secs_f64(wait));
    }
}

/// Runs each frame: opens the group the pointer is on, and closes the one it left.
pub fn step(c: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    let Some(menu) = &mut c.layers.menu else {
        return false;
    };
    if menu.over == menu.open {
        return false;
    }
    if clock < menu.until {
        tx.wake_after(Duration::from_secs_f64(menu.until - clock));
        return false;
    }
    // The keyboard goes on from the group that opens, or else from the one that closes.
    if let Some(group) = menu.over.or(menu.open) {
        tx.focus(group.keys()[0], tx.focus_visible());
    }
    menu.open = menu.over;
    true
}

/// Opens a group's menu, and with the keyboard goes into it.
fn enter(c: &mut Canvas, group: Group, tx: &mut Tx) {
    let first = match group {
        Group::Blend => Some(blend_key(c.stack().active().blend)),
        Group::Merge => (MERGES.iter())
            .find(|(_, _, command)| shortcuts::works(c, *command))
            .map(|(key, ..)| (*key).to_owned()),
    };
    if let Some(menu) = &mut c.layers.menu {
        (menu.open, menu.over) = (Some(group), Some(group));
    }
    if let Some(first) = first.filter(|_| tx.focus_visible()) {
        tx.focus_when_shown(first, true);
    }
}

/// The keys that go in and out of the groups, and past the slider, whose arrows are its own. All
/// others are for whoever asks.
pub fn menu_keys(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(menu) = c.layers.menu.as_mut().filter(|_| ev.mods == Mods::NONE) else {
        return false;
    };
    if c.dock.typing.is_some() {
        return false;
    }
    let on = |key: &str| tx.focused() == Some(key);
    let enters = matches!(ev.key, Key::Right | Key::Enter) || ev.key == Key::Text(" ".into());
    let group = [Group::Blend, Group::Merge]
        .into_iter()
        .find(|group| on(group.keys()[0]));
    match (&ev.key, menu.open) {
        (Key::Down, _) if on("layer-opacity") => {
            tx.focus(if features::places::has("layer-blend") { "layer-blend" } else { "layer-rename" }, true);
        }
        (Key::Up, _) if on("layer-opacity") => tx.focus("layer-delete", true),
        (key, Some(open))
            if *key == Key::Escape || *key == Key::Left && tx.focus_within(open.keys()[2]) =>
        {
            (menu.open, menu.over) = (None, None);
            tx.focus(open.keys()[0], tx.focus_visible());
        }
        (_, _) if enters && let Some(group) = group => enter(c, group, tx),
        _ => return false,
    }
    true
}

const MERGES: [(&str, &str, Command); 3] = [
    ("layer-merge-down", "Down", Command::MergeDown),
    ("layer-merge-picked", "Picked", Command::MergePicked),
    ("layer-merge-visible", "Visible", Command::MergeVisible),
];

fn blend_key(blend: Blend) -> String {
    format!("blend-{}", Blend::NAMES[blend as usize])
}

/// The open menus, drawn at the window's root so the panel's clip and scroll leave them whole.
pub fn menu(c: &Canvas) -> Vec<El> {
    let Some(menu) = &c.layers.menu else {
        return Vec::new();
    };
    let beside = menu.open.map(|group| match group {
        Group::Blend => blends(c),
        Group::Merge => merges(c),
    });
    [actions(c, menu)].into_iter().chain(beside).collect()
}

fn shut(c: &mut Canvas) {
    c.layers.menu = None;
}

/// A row in a menu that does what a command does.
fn item(c: &Canvas, key: &'static str, name: &'static str, command: Command) -> El {
    let t = c.theme();
    let (color, icon_color) = if command == Command::DeleteLayer {
        (t.danger, t.danger)
    } else {
        (t.ink, t.icon)
    };
    let picture = icon(command).unwrap_or(LAYERS);
    let row = menu_item(key, name, (color, icon_color), picture, t)
        .on_press(move |c: &mut Canvas, tx: &mut Tx| {
            shut(c);
            shortcuts::act(c, command, None, tx);
        })
        .child(
            text(key_bindings::caps(command).join("+"))
                .font(TextStyle::new(12.0, 450.0))
                .color(t.readout.alpha(0.5)),
        );
    off(row, !shortcuts::works(c, command))
}

/// A row that opens a menu beside it.
fn group(c: &Canvas, menu: &Menu, group: Group, name: &'static str, icon: Icon, now: &str) -> El {
    let t = c.theme();
    let [key, beside, _] = group.keys();
    let on = menu.open == Some(group);
    let row = menu_item(key, name, (t.ink, t.icon), icon, t)
        .has_popup(HasPopup::Menu)
        .expanded(on)
        .a11y_value(now)
        .child(words(now, 12.0, t.readout.alpha(0.7)))
        .child(line_icon(CHEVRON, 14.0, t.quiet).rotate(-FRAC_PI_2))
        // Its menu goes beside this, so that the rows there are level with it.
        .child(el().key(beside).absolute(-4.0, -4.0).size(MENU, 30.0 + 8.0))
        .on_hover_change(move |c: &mut Canvas, inside, tx: &mut Tx| {
            if inside {
                aim(c, Some(group), tx);
            }
        })
        .on_press(move |c: &mut Canvas, tx: &mut Tx| enter(c, group, tx));
    if on {
        row.fill(t.highlight.alpha(0.085))
    } else {
        row
    }
}

fn actions(c: &Canvas, menu: &Menu) -> El {
    let t = c.theme();
    let layer = c.stack().active();
    // On any other row the menu beside this one closes.
    let plain = |row: El| {
        row.on_hover_change(|c: &mut Canvas, inside, tx: &mut Tx| {
            if inside {
                aim(c, None, tx);
            }
        })
    };
    let item = |key, name, command| plain(item(c, key, name, command));
    let line = || el().h(1.0).mx(8.0).my(4.0).fill(hairline(t));
    let solo = if c.solo() {
        tr!("layers.panel.show_all_layers")
    } else {
        tr!("settings.keys.show_only_this_layer")
    };
    let blend = group(
        c,
        menu,
        Group::Blend,
        tr!("layers.panel.blend"),
        DROP,
        layer.blend.name(),
    );
    let merge = group(c, menu, Group::Merge, tr!("layers.panel.merge"), DOWN, "");
    let merges = MERGES
        .iter()
        .any(|(_, _, command)| shortcuts::works(c, *command));
    menu_surface("layer-menu", tr!("layers.panel.layer_actions"), t)
        .w(MENU)
        .focus_return(sheet_key(layer.id))
        .modal(true, shut)
        .children(
            features::places::has("layer-opacity")
                .then(|| plain(el().pb(2.0).child(opacity(c, layer, MENU - 8.0)))),
        )
        .children(features::places::has("layer-blend").then(|| off(blend, layer.locked)))
        .children((features::places::has("layer-opacity") || features::places::has("layer-blend")).then(line))
        .child(item(
            "layer-rename",
            tr!("sidebar.rename"),
            Command::RenameLayer,
        ))
        .child(item(
            "layer-duplicate",
            tr!("settings.keys.duplicate"),
            Command::DuplicateLayer,
        ))
        .child(item("layer-only", solo, Command::SoloLayer))
        .child(line())
        .child(item(
            "layer-select",
            tr!("layers.panel.select_all_on_it"),
            Command::SelectLayer,
        ))
        .child(item(
            "layer-take",
            tr!("layers.panel.move_selection_here"),
            Command::ToLayer,
        ))
        .children(features::places::has("layer-merge").then(|| off(merge, !merges)))
        .child(line())
        .child(item(
            "layer-delete",
            tr!("common.delete"),
            Command::DeleteLayer,
        ))
        .anchored_rect_fit(
            [menu.at[0], menu.at[1], 0.0, 0.0],
            Side::Bottom,
            Align::Start,
            2.0,
        )
}

/// The menu of a group, beside its row.
fn beside(group: Group, name: &'static str, width: f32, t: &Theme) -> El {
    let [_, beside, key] = group.keys();
    menu_surface(key, name, t)
        .w(width)
        .on_hover_change(move |c: &mut Canvas, inside, tx: &mut Tx| {
            if inside {
                aim(c, Some(group), tx);
            }
        })
        .anchored_fit(beside, Side::Right, Align::Start, 4.0)
}

fn merges(c: &Canvas) -> El {
    let rows = MERGES.map(|(key, name, command)| item(c, key, crate::interface::i18n::label(name), command));
    beside(Group::Merge, tr!("layers.panel.merge"), 190.0, c.theme()).children(rows)
}

/// The menu stays open, to try one after another.
fn blends(c: &Canvas) -> El {
    let t = c.theme();
    let now = c.stack().active().blend;
    let item = |blend: Blend| {
        let name = blend.name();
        pressable(blend_key(blend), name, t, move |c, _| {
            c.finish_work();
            let stack = restyle(c, |layer| layer.blend = blend);
            c.restack(stack, None);
        })
        .role("menuitemradio")
        .checked(blend == now)
        .h(30.0)
        .px(10.0)
        .gap(10.0)
        .radius(9.0)
        .child(words(name, 13.0, t.ink).grow(1.0))
        .children((blend == now).then(|| line_icon(CHECK, 14.0, t.icon)))
    };
    let rows = Blend::ALL.iter().map(|blend| item(*blend));
    beside(Group::Blend, tr!("layers.panel.blend"), 148.0, t).children(rows)
}

/// Whether a merge would do anything, for the commands.
pub fn merge(command: Command) -> Option<Merge> {
    Some(match command {
        Command::MergeDown => Merge::Down,
        Command::MergePicked => Merge::Picked,
        Command::MergeVisible => Merge::Visible,
        _ => return None,
    })
}
