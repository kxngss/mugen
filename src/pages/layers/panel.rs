//! The layers of the page in a panel over the board: a pile of sheets, the top one first. It can be
//! dragged anywhere, keeps to the corner it was left near, and folds into a small bar there.

pub(crate) mod highlight;
pub mod menu;
pub(crate) mod placement;
pub(crate) mod row_input;
mod rows;

use super::Layer;
use crate::app_settings::{self, Set};
use crate::canvas::Canvas;
use crate::commands::key_bindings::{self, Command};
use crate::interface::icons::line_icon;
use crate::interface::icons::{self, Icon};
use crate::interface::layout::{Corner, Scale};
use crate::interface::menu_parts::{PLUS, button, tip};
use crate::interface::motion::{CLEAR, DIM, HOVER, LEAVE, LIFT, Paced, SETTLE, SETTLED, SHIFT};
use crate::interface::panel_controls::{BIN, LAYERS, PENCIL, picked_fill};
use crate::interface::pointers::dress;
use crate::interface::slider::{Slide, slide};
use crate::interface::surfaces;
use crate::object::frame::View;
use crate::object::{self, Object};
use crate::tools::Tool;
use crate::tools::select::arrange::Action;
use highlight::Over;
use menu::Menu;
use placement::{APART, Carried, Place, Spot, carry, fold, nudge, offset, spot};
use row_input::{Lift, SLOP, reveal};
use rows::{EYE, SHUT, Sort, list};
use rune::prefs::Prefs;
use rune::{
    Anim, Cursor, Drag, El, LineCap, MagnifyEvent, Phase, PointerButton, Shape, Side, TextEdit,
    TextStyle, Transition, Tx, WheelEvent, col, el, row, text,
};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

const WIDTH: f32 = 236.0;
/// The tallest it gets, however many layers there are.
const TALLEST: f32 = 420.0;
pub const HEADER: f32 = 44.0;
/// Row pitch, and the card inside it.
pub const ROW: f32 = 44.0;
const CARD: f32 = 42.0;
/// A layer's picture.
pub const THUMB: [f32; 2] = [40.0, 30.0];
/// An object in an unfolded layer.
const LINE: f32 = 28.0;
const PAD: f32 = 6.0;
/// Folded.
const SMALL: [f32; 2] = [172.0, 44.0];

fn scale(c: &Canvas) -> Scale {
    Scale::now(&c.dock, Set::LayersSize, c.viewport())
}

/// A measure of the panel at the size it has.
pub fn sized(c: &Canvas, measure: f32) -> f32 {
    scale(c).of(measure)
}

pub fn lettered(c: &Canvas, size: f32) -> f32 {
    scale(c).letters(size)
}

const FOLDED: &str = "layers.folded";
/// The field for a name. Shortcuts leave alone what is typed into it.
const NAME: &str = "type-layer";

const ONLY: Icon = &[
    "M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z",
    "M3 7V5a2 2 0 0 1 2-2h2M17 3h2a2 2 0 0 1 2 2v2M21 17v2a2 2 0 0 1-2 2h-2M7 21H5a2 2 0 0 1-2-2v-2",
];

/// A sheet coming down on another.
const DOWN: Icon = &["M12 3v11M8 10l4 4 4-4M4 20h16"];

pub struct Panel {
    /// Layers marked besides the active one, for what is done with several.
    pub picked: Vec<u64>,
    folded: bool,
    /// How far it is from the sides of its corner, which is a setting. So it stays there when the
    /// window changes size.
    offset: [f32; 2],
    carried: Option<Carried>,
    /// Layers that show the objects on them.
    unfolded: Vec<u64>,
    /// The sorts of a layer that list what is in them.
    listed: Vec<(u64, Sort)>,
    over: Option<Over>,
    menu: Option<Menu>,
    rename: Option<u64>,
    draft: TextEdit,
    lift: Option<Lift>,
    /// The list's scroll offset.
    scroll: f32,
    /// The layers as they were when a drag of the opacity began.
    held: Option<super::Stack>,
}

impl Panel {
    pub fn read(prefs: &Prefs) -> Self {
        Self {
            picked: Vec::new(),
            folded: prefs.get(FOLDED).unwrap_or(false),
            offset: offset(prefs).unwrap_or(APART),
            carried: None,
            unfolded: Vec::new(),
            listed: Vec::new(),
            over: None,
            menu: None,
            rename: None,
            draft: TextEdit::default(),
            lift: None,
            scroll: 0.0,
            held: None,
        }
    }

    fn place(&self) -> Place {
        let corner = Corner::ALL[app_settings::pick(Set::LayersAt)];
        let [dx, dy] = self.offset;
        Place {
            right: corner.right(),
            bottom: corner.bottom(),
            dx,
            dy,
        }
    }

    fn set_place(&mut self, place: Place) {
        let corner = Corner::at(place.right, place.bottom);
        app_settings::show(Set::LayersAt, corner as usize as f64);
        self.offset = [place.dx, place.dy];
    }

    /// Whether it was dragged away from its corner.
    pub fn moved(&self) -> bool {
        self.offset != APART
    }

    /// Whether the menu of a layer is open, which then has the keyboard.
    pub fn has_menu(&self) -> bool {
        self.menu.is_some()
    }

    /// Lets go of whatever is being done to a layer.
    pub fn forget(&mut self) {
        self.picked.clear();
        (self.over, self.menu, self.rename) = (None, None, None);
        (self.lift, self.carried, self.held) = (None, None, None);
    }

    /// Whether a layer is held by a drag.
    pub fn lifting(&self) -> bool {
        self.lift.is_some()
    }

    /// Whether something is being done in the panel.
    pub fn busy(&self) -> bool {
        self.menu.is_some()
            || self.rename.is_some()
            || self.lift.is_some()
            || self.carried.is_some()
            || self.held.is_some()
    }

    /// Whether a name is being typed.
    pub fn renaming(&self) -> bool {
        self.rename.is_some()
    }
}

/// Saves a name being typed.
pub fn settle(c: &mut Canvas) {
    if let Some(id) = c.layers.rename.take() {
        let name = std::mem::take(&mut c.layers.draft.text);
        super::rename(c, id, &name);
    }
}

/// Changes what the picked layers look like, all alike. Locked ones stay as they are.
fn restyle(c: &Canvas, by: impl Fn(&mut Layer)) -> super::Stack {
    let mut stack = c.stack().clone();
    for id in super::picked(c) {
        if let Some(layer) = stack.get_mut(id).filter(|layer| !layer.locked) {
            by(layer);
        }
    }
    stack
}

/// A command's icon in the menu and the palette.
pub fn icon(command: Command) -> Option<Icon> {
    Some(match command {
        Command::NewLayer => PLUS,
        Command::RenameLayer => PENCIL,
        Command::DuplicateLayer => icons::action(Action::Duplicate),
        Command::DeleteLayer => BIN,
        Command::RaiseLayer => icons::action(Action::Forward),
        Command::LowerLayer => icons::action(Action::Backward),
        Command::HideLayer => EYE,
        Command::LockLayer => icons::action(Action::Lock),
        Command::SoloLayer => ONLY,
        Command::SelectLayer => icons::tool(Tool::Select),
        Command::MergeDown | Command::MergePicked | Command::ToLayer => DOWN,
        Command::MergeVisible => LAYERS,
        _ => return None,
    })
}

/// What has to stay a drawing of its own: how large it is on the board, and where.
fn fitted(objects: &[Arc<Object>], [w, h]: [f64; 2]) -> Option<View> {
    let [l, t, r, b] = object::extent(objects)?;
    let zoom = ((w - 4.0) / (r - l).max(1.0)).min((h - 4.0) / (b - t).max(1.0));
    Some(View {
        origin: [
            w / 2.0 - (l + r) * zoom / 2.0,
            h / 2.0 - (t + b) * zoom / 2.0,
        ],
        zoom,
        size: [w, h],
    })
}

/// What a thumbnail shows, as one number that changes with it.
fn stamp(objects: &[Arc<Object>]) -> u64 {
    let mut all = DefaultHasher::new();
    object::graph::plot::made().hash(&mut all);
    for object in objects {
        object.rev.hash(&mut all);
    }
    all.finish()
}

/// The pile the layers are: a sheet for each, the active one lifted off the rest and lit, a hidden
/// one only as its outline. Of many it shows those around the active one.
fn pile(c: &Canvas) -> El {
    const MOST: usize = 5;
    let t = c.theme();
    let all = &c.stack().all;
    let active = c.stack().at(c.stack().active).unwrap_or(0);
    let from = active
        .saturating_sub(MOST / 2)
        .min(all.len().saturating_sub(MOST));
    let shown = &all[from..all.len().min(from + MOST)];
    let step = if shown.len() > 3 { 3.0 } else { 4.0 };
    let foot = 6.5 + step * (shown.len() - 1) as f32 / 2.0;
    let sheets = shown.iter().enumerate().map(|(i, layer)| {
        let on = layer.id == c.stack().active;
        let seen = c.sees(layer);
        let corners = [[11.0, 0.75], [21.0, 5.5], [11.0, 10.25], [1.0, 5.5]];
        let tone = if on {
            t.ink
        } else {
            t.icon.mix(t.surface, 0.5)
        };
        let mut sheet = Shape::new();
        if seen {
            // The edge it casts on the one under it.
            sheet = sheet.fill(corners.map(|[x, y]| [x, y + 1.0]).to_vec(), t.surface);
            sheet = sheet.fill(corners.to_vec(), tone);
        } else {
            for k in 0..4 {
                let (a, b) = (corners[k], corners[(k + 1) % 4]);
                sheet = sheet.segment(a, b, 1.0, LineCap::Round, tone.alpha(0.7));
            }
        }
        let rise = if on && shown.len() > 1 { 2.0 } else { 0.0 };
        el().key(format!("pile-{}", layer.id))
            .absolute(0.0, 0.0)
            .size(22.0, 12.0)
            .offset(0.0, foot - step * i as f32 - rise)
            .offset_motion(LIFT)
            .pixel_snap_offset(false)
            .transition(
                Transition::offset(0.0, -6.0)
                    .combined(Transition::opacity())
                    .paced(SETTLE, SETTLED),
            )
            .shape(sheet)
    });
    let pile = el()
        .size(22.0, 24.0)
        .scale(scale(c).0)
        .a11y_hidden()
        .children(sheets);
    el().size(sized(c, 22.0), sized(c, 24.0))
        .center()
        .child(pile)
}

/// The panel, or the small bar. `(w, h)` is the window.
pub fn view(c: &Canvas, (w, h): (f32, f32)) -> Option<El> {
    let t = c.theme();
    let Spot { rect, small } = spot(c, (w, h))?;
    let [_, _, width, height] = rect;
    let place = Place::of(rect, (w, h));
    let held = c.layers.carried.as_ref().is_some_and(|held| held.moved);
    let clear = crate::interface::auto_hide::layers(c);
    let radius = if small { height / 2.0 } else { sized(c, 20.0) };
    // It grows out of its corner, and stays there with it when the window changes size.
    let cornered = |stack: El| {
        let stack = if place.right {
            stack.items_end()
        } else {
            stack.items_start()
        };
        if place.bottom {
            stack.justify_end()
        } else {
            stack
        }
    };
    let placed = |panel: El| {
        let panel = panel
            .animated_width(width, SHIFT)
            .animated_height(height, SHIFT)
            .radius(radius)
            .offset(
                if place.right { -place.dx } else { place.dx },
                if place.bottom { -place.dy } else { place.dy },
            )
            .offset_motion(if held { Anim::INSTANT } else { SHIFT.into() })
            .opacity(clear)
            .opacity_motion(if clear < 1.0 { DIM } else { CLEAR });
        cornered(col().absolute(0.0, 0.0)).size(w, h).child(panel)
    };
    // The panel clips what it holds, its own shadow included, so a twin under it casts one.
    let rise = if held { 30.0 } else { 20.0 };
    let shadow = placed(surfaces::floating(el(), rise, t).key("layers-shadow")).a11y_hidden();
    let inside = if small { bar(c) } else { sheets(c, height) };
    let shell = surfaces::rim(el(), t)
        .key("layers")
        .role("region")
        .label(tr!("settings.keys.layers"))
        .clip_rounded(radius)
        .child(surfaces::glass(0.97, t))
        .hit()
        .cursor(dress(Cursor::Default))
        .pointer_buttons([PointerButton::Middle, PointerButton::Secondary])
        .on_drag(|_: &mut Canvas, _: &mut Drag, _: &mut Tx| {})
        .on_wheel(|_: &mut Canvas, _: WheelEvent, _: &mut Tx| true)
        .on_magnify(|_: &mut Canvas, _: MagnifyEvent, _: &mut Tx| true)
        .child(
            cornered(col().absolute(0.0, 0.0))
                .w_full()
                .h_full()
                .child(inside),
        );
    Some(
        el().absolute(0.0, 0.0)
            .size(w, h)
            .child(shadow)
            .child(placed(shell)),
    )
}

/// The panel folded up: the pile, and the name of the layer on which one draws.
fn bar(c: &Canvas) -> El {
    let t = c.theme();
    let layer = c.stack().active();
    let state = if !c.sees(layer) {
        Some(SHUT)
    } else if layer.locked {
        Some(icons::action(Action::Lock))
    } else {
        None
    };
    let label = tr!("layers.panel.show_layers_name", name = layer.name);
    let open = button("layers-open", label, t, |c, tx| fold(c, false, tx))
        .expanded(false)
        .size(sized(c, SMALL[0]), sized(c, SMALL[1]))
        .radius(sized(c, 22.0))
        .justify_start()
        .pl(sized(c, 14.0))
        .pr(sized(c, 16.0))
        .gap(sized(c, 11.0))
        .press_scale(0.98)
        .click_slop(SLOP)
        .on_drag(carry)
        .on_key(nudge)
        .child(pile(c))
        .child(
            text(layer.name.clone())
                .key(format!("bar-name-{}", layer.id))
                .font(TextStyle::new(lettered(c, 14.0), 520.0))
                .color(t.ink)
                .grow(1.0)
                .shrink()
                .truncate()
                .transition(Transition::opacity().paced(HOVER, LEAVE)),
        )
        .children(state.map(|icon| line_icon(icon, sized(c, 15.0), t.quiet)));
    let what = tr!("layers.panel.layers_drag_to_move");
    tip(open, what, Vec::new()).help_side(side(c))
}

/// The side of the panel that faces the middle of the window.
fn side(c: &Canvas) -> Side {
    if c.layers.place().bottom {
        Side::Top
    } else {
        Side::Bottom
    }
}

/// All of the panel: its header and the list.
fn sheets(c: &Canvas, height: f32) -> El {
    let t = c.theme();
    let picked = super::picked(c).len();
    let hint = |button: El, what: &str, keys: Vec<String>| tip(button, what, keys);
    let title = if picked > 1 {
        tr!("layers.panel.picked_layers_picked", picked = picked)
    } else {
        tr!("settings.keys.layers").to_owned()
    };
    let carried = c.layers.carried.as_ref().is_some_and(|held| held.moved);
    let header = row()
        .key("layers-header")
        .size(sized(c, WIDTH), sized(c, HEADER))
        .px(sized(c, 7.0))
        .gap(sized(c, 2.0))
        .items_center()
        .hit()
        .cursor(dress(if carried {
            Cursor::Grabbing
        } else {
            Cursor::Grab
        }))
        .on_drag(carry)
        .child(
            hint(
                button(
                    "layers-fold",
                    tr!("layers.panel.collapse_layers"),
                    t,
                    |c, tx| fold(c, true, tx),
                ),
                tr!("layers.panel.collapse_layers"),
                Vec::new(),
            )
            .size(sized(c, 34.0), sized(c, 32.0))
            .child(pile(c)),
        )
        .child(
            row()
                .key("layers-grip")
                .role("button")
                .label(tr!("layers.panel.layers_panel_the_arrow_keys_move_it"))
                .focusable(true)
                .hit()
                .on_drag(carry)
                .cursor(dress(if carried {
                    Cursor::Grabbing
                } else {
                    Cursor::Grab
                }))
                .focus_ring(1.5, -1.5, t.focus)
                .on_key(nudge)
                .grow(1.0)
                .h(sized(c, 32.0))
                .px(sized(c, 5.0))
                .radius(sized(c, 10.0))
                .items_center()
                .child(
                    text(title)
                        .font(TextStyle::new(lettered(c, 13.5), 560.0))
                        .color(t.ink)
                        .truncate(),
                ),
        )
        // A page of which only a part shows says so, and has the way back.
        .children(c.solo().then(|| {
            hint(
                button(
                    "layers-solo",
                    tr!("layers.panel.show_all_layers_again"),
                    t,
                    |c, _| c.set_solo(false),
                ),
                tr!("layers.panel.show_all_layers_again"),
                key_bindings::caps(Command::SoloLayer),
            )
            .size(sized(c, 30.0), sized(c, 30.0))
            .radius(sized(c, 9.0))
            .fill(picked_fill(t)[0])
            .hover_fill(picked_fill(t)[1])
            .transition(Transition::opacity().paced(HOVER, LEAVE))
            .child(line_icon(ONLY, sized(c, 15.0), t.ink))
        }))
        .child(
            hint(
                button("layers-add", tr!("settings.keys.new_layer"), t, |c, tx| {
                    settle(c);
                    super::add(c);
                    reveal(c, tx);
                }),
                tr!("settings.keys.new_layer"),
                key_bindings::caps(Command::NewLayer),
            )
            .size(sized(c, 30.0), sized(c, 30.0))
            .child(line_icon(PLUS, sized(c, 17.0), t.icon)),
        );
    col()
        .size(sized(c, WIDTH), height)
        .child(header)
        .child(list(c, height - sized(c, HEADER) - sized(c, PAD)))
}

fn opacity(c: &Canvas, layer: &Layer, width: f32) -> El {
    let to = |c: &mut Canvas, value: f64| {
        let value = value.round().clamp(0.0, 100.0);
        c.try_stack(restyle(c, |layer| layer.opacity = value));
    };
    let set = move |c: &mut Canvas, value: f64| {
        c.finish_work();
        to(c, value);
        c.settle_stack();
    };
    let of = Slide {
        key: "layer-opacity".into(),
        id: "layer-opacity",
        name: tr!("tools.opacity"),
        named: false,
        range: [0.0, 100.0],
        now: layer.opacity,
        step: 1.0,
        unit: "%",
        share: Some((layer.opacity / 100.0) as f32),
        held: c.layers.held.is_some(),
        off: layer.locked,
    };
    slide(c, of, width, c.theme(), set)
        .on_drag(move |c: &mut Canvas, d: &mut Drag, _: &mut Tx| {
            if d.phase == Phase::Down {
                c.finish_work();
                c.settle_stack();
                c.layers.held = Some(c.stack().clone());
            }
            if d.phase == Phase::Up {
                let held = c.layers.held.take();
                if let Some(held) = held.filter(|_| d.cancelled()) {
                    c.try_stack(held);
                }
                // One step back for the whole drag.
                c.settle_stack();
            } else if c.layers.held.is_some() {
                to(c, f64::from(crate::interface::i18n::fraction(d.x, d.w)) * 100.0);
            }
        })
        .on_step(move |c: &mut Canvas, steps: i32, _: &mut Tx| {
            set(c, c.stack().active().opacity + f64::from(steps));
        })
}

#[cfg(test)]
mod tests;
