//! A picture that is on the board already: the menu a right click on it opens, and its properties
//! beside it, which change it as they are set. Sounds have the same properties panel, with how they
//! are played.

use crate::app::features;
use crate::app::features::owners::Owned;
use crate::app_settings::Set;
use crate::canvas::Canvas;
use crate::commands::key_bindings::{self, Command};
use crate::interface::icons::line_icon;
use crate::interface::menu_parts::{menu_item, menu_surface};
use crate::interface::motion::{HOVER, LEAVE, PRESS, Paced, RELEASE, SETTLE, SETTLED};
use crate::interface::panel_controls::{CLOSE, RESET, hairline, pressable};
use crate::interface::surfaces::{card, words};
use crate::interface::{icons, layout};
use crate::object::frame::View;
use crate::object::{Kind, Object};
use crate::toolbar::{controls, panel};
use crate::tools::select::arrange::Action;
use crate::tools::{Field, Tool, clipboard, fields, select};
use rune::{
    Align, Cursor, Drag, El, Phase, ScrollSpec, Side, TextStyle, Transition, Tx, col, el, row, text,
};
use std::sync::Arc;

const WIDTH: f32 = 312.0;
const HEIGHT: f32 = 560.0;
const HEADER: f32 = 46.0;
const PAD: f32 = 12.0;
/// Height of the line that says it is locked.
const LOCKED: f32 = 40.0;
/// Between the panel and the picture, and between it and the window's edge.
const GAP: f32 = 14.0;

// Lucide (ISC): sliders-horizontal.
pub const SLIDERS: icons::Icon = &[
    "M21 4h-7M10 4H3",
    "M21 12h-9M8 12H3",
    "M21 20h-5M12 20H3",
    "M14 2v4M8 10v4M16 18v4",
];
// Lucide (ISC): copy, with its back sheet left out.
const COPY: icons::Icon = &[
    "M15 2H6a2 2 0 0 0-2 2v13",
    "M9 6h9a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H9a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z",
];

#[derive(Default)]
pub struct Editing {
    /// Where the menu opened, while it is.
    menu: Option<[f32; 2]>,
    /// Where the properties lie, while they are open.
    place: Option<[f32; 2]>,
    /// Where they were when a drag of their header began.
    from: Option<[f32; 2]>,
}

impl Editing {
    pub fn is_open(&self) -> bool {
        self.place.is_some()
    }
}

/// The picture or sound they are about: the only thing selected.
pub fn subject(c: &Canvas) -> Option<Arc<Object>> {
    match &c.selected()[..] {
        [one] if matches!(one.kind(), Kind::Image | Kind::Audio) => Some(one.clone()),
        _ => None,
    }
}

/// Whether the properties are open for what is selected, which then says nothing about the
/// pictures and sounds still to come.
pub fn holds(c: &Canvas) -> bool {
    c.photo.is_open() && subject(c).is_some()
}

/// A right click on the board that did not move: on a picture, it opens that picture's menu.
pub fn click(c: &mut Canvas, at: [f32; 2], tx: &mut Tx) {
    let Some(object) = select::top(c, c.world(at)).filter(|o| o.kind() == Kind::Image) else {
        return;
    };
    c.finish_work();
    c.set_tool(Tool::Select);
    c.cropping = None;
    c.selection = vec![object.id];
    c.photo.menu = Some(at);
    tx.focus("image-crop", tx.focus_visible());
}

/// The settings the panel shows for something.
fn offered(object: &Object) -> Vec<&'static Field> {
    let sound = object.kind() == Kind::Audio;
    let all = fields(if sound { Tool::Audio } else { Tool::Image }).iter();
    all.filter(|field| field.allowed() && (!sound || field.section == "Playback"))
        .collect()
}

/// Opens the properties of the picture or sound that is selected, beside it.
pub fn open(c: &mut Canvas, tx: &mut Tx) -> bool {
    let Some(object) = subject(c) else {
        return false;
    };
    // A picture always has some of its settings.
    if object.kind() == Kind::Audio && !features::on_and_off::edits(c, &object) {
        return true;
    }
    c.finish_work();
    c.settle_tools();
    c.dock.close();
    c.cropping = None;
    c.photo.menu = None;
    c.photo.place = Some(beside(c, &object, &c.board_view()));
    tx.focus("image-close", tx.focus_visible());
    true
}

pub fn close(c: &mut Canvas, tx: &mut Tx) {
    c.settle_tools();
    c.dock.close();
    c.photo = Editing::default();
    tx.blur();
}

/// Lets go of the panel once what it is about is not selected any more.
pub fn poll(c: &mut Canvas) -> bool {
    let gone = c.photo.is_open() && (subject(c).is_none() || c.dock.open);
    if gone {
        c.photo.place = None;
        c.dock.typing = None;
        c.dock.color = None;
        c.settle_tools();
    }
    gone
}

fn size(c: &Canvas) -> [f32; 2] {
    let (w, h) = c.viewport();
    // The few settings of a sound need no more room than they take.
    let high = subject(c)
        .filter(|o| o.kind() == Kind::Audio)
        .map_or(HEIGHT, |o| {
            let rows = offered(&o).len() + usize::from(o.locked);
            let extra = if o.locked { LOCKED - controls::ROW } else { 0.0 };
            HEADER + rows as f32 * (controls::ROW + controls::GAP) - controls::GAP + extra + PAD
        });
    [
        WIDTH.min(w - 2.0 * GAP),
        high.min(h - layout::UNDER - 2.0 * GAP).max(HEADER + 60.0),
    ]
}

/// Right of it if there is room, or else left of it, or as close to that as can be.
fn beside(c: &Canvas, object: &Object, view: &View) -> [f32; 2] {
    let [w, h] = size(c);
    let [l, t, r, b] = object.frame.bounds(0.0);
    let ([l, t], [r, _]) = (view.point([l, t]), view.point([r, b]));
    let viewport = c.viewport();
    let right = r + GAP + w <= viewport.0 - GAP;
    let x = if right || l - GAP - w < GAP {
        r + GAP
    } else {
        l - GAP - w
    };
    layout::clear(c, [x, t, w, h], GAP, viewport)
}

/// Takes back everything the panel can change, as one step.
fn reset(c: &mut Canvas) {
    let Some(object) = subject(c) else {
        return;
    };
    let base = c.shown().base();
    for field in offered(&object) {
        c.set_tool_value(field, &(field.get)(&base));
    }
    c.settle_tools();
}

/// The menu, drawn at the window's root.
pub fn menu(c: &Canvas) -> Option<El> {
    let t = c.theme();
    let [x, y] = c.photo.menu?;
    subject(c)?;
    let item = |key: &'static str,
                name: &'static str,
                icon: icons::Icon,
                keys: Vec<String>,
                works: bool,
                run: Box<dyn Fn(&mut Canvas, &mut Tx)>| {
        let color = if key == "image-delete" {
            t.danger
        } else {
            t.ink
        };
        let icon_color = if key == "image-delete" {
            t.danger
        } else {
            t.icon
        };
        debug_assert!(features::places::placed(key), "{key} has no place in src/app/features/places.rs");
        let row = menu_item(key, name, (color, icon_color), icon, t)
            .on_press(move |c: &mut Canvas, tx: &mut Tx| {
                c.photo.menu = None;
                run(c, tx);
            })
            .child(
                text(keys.join("+"))
                    .font(TextStyle::new(12.0, 450.0))
                    .color(t.readout.alpha(0.5)),
            );
        crate::interface::panel_controls::off(row, !works)
    };
    let act = |key: &'static str, action: Action| {
        item(
            key,
            action.name(c),
            icons::action(action),
            action.keys(),
            action.works(c),
            Box::new(move |c, _| action.run(c)),
        )
    };
    let line = || el().h(1.0).mx(8.0).my(4.0).fill(hairline(t));
    Some(
        menu_surface("image-menu", tr!("tools.image.edit.image_actions"), t)
            .w(236.0)
            .modal(true, |c: &mut Canvas| c.photo.menu = None)
            .child(act("image-crop", Action::Crop))
            .child(act("image-flip-x", Action::FlipX))
            .child(act("image-flip-y", Action::FlipY))
            .child(line())
            .child(item(
                "image-copy",
                tr!("edit.copy"),
                COPY,
                key_bindings::caps(Command::Copy),
                true,
                Box::new(|c, tx| {
                    clipboard::copy(c, tx);
                }),
            ))
            .child(act("image-duplicate", Action::Duplicate))
            .child(act("image-front", Action::Front))
            .child(act("image-back", Action::Back))
            .child(act("image-lock", Action::Lock))
            .child(line())
            .child(item(
                "image-properties",
                tr!("tools.image.edit.properties"),
                SLIDERS,
                key_bindings::caps(Command::Properties),
                true,
                Box::new(|c, tx| {
                    open(c, tx);
                }),
            ))
            .child(line())
            .child(act("image-delete", Action::Delete))
            .anchored_rect_fit([x, y, 0.0, 0.0], Side::Bottom, Align::Start, 2.0),
    )
}

/// The properties, over the board.
pub fn view(c: &Canvas) -> Option<El> {
    let t = c.theme();
    let at = c.photo.place?;
    let object = subject(c)?;
    let [width, height] = size(c);
    let [x, y] = layout::inside([at[0], at[1], width, height], GAP, c.viewport());
    let tools = c.shown();
    let sound = object.kind() == Kind::Audio;
    let title = if sound {
        tr!("tools.speech.audio_properties")
    } else {
        tr!("settings.keys.image_properties")
    };
    let all = offered(&object);
    let changed = all.iter().any(|field| field.changed(&tools));
    let button = |key: &'static str, name: &'static str, icon, act: fn(&mut Canvas, &mut Tx)| {
        pressable(key, name, t, act)
            .size(28.0, 28.0)
            .center()
            .radius(8.0)
            .help(name)
            .press_scale(0.88)
            .press_motion(PRESS, RELEASE)
            .child(line_icon(icon, 14.0, t.icon))
    };
    let header = row()
        .key("image-header")
        .size(width, HEADER)
        .pl(PAD + 4.0)
        .pr(9.0)
        .gap(4.0)
        .items_center()
        .hit()
        .cursor(if c.photo.from.is_some() {
            Cursor::Grabbing
        } else {
            Cursor::Grab
        })
        .on_drag(|c: &mut Canvas, d: &mut Drag, _: &mut Tx| {
            if d.phase == Phase::Down {
                c.photo.from = c.photo.place;
            }
            if let Some([x, y]) = c.photo.from {
                let [w, h] = size(c);
                let to = [x + d.dx, y + d.dy, w, h];
                c.photo.place = Some(layout::inside(to, GAP, c.viewport()));
            }
            if d.phase == Phase::Up {
                if d.cancelled() {
                    c.photo.place = c.photo.from;
                }
                c.photo.from = None;
            }
        })
        .child(
            text(title)
                .font(TextStyle::new(14.0, 580.0))
                .color(t.ink)
                .role("heading")
                .grow(1.0),
        )
        .children((changed && !object.locked).then(|| {
            button(
                "image-reset",
                tr!("settings.rows.reset_all_2"),
                RESET,
                |c, _| reset(c),
            )
            .transition(Transition::scale(0.6).paced(HOVER, LEAVE))
        }))
        .child(button("image-close", tr!("common.close"), CLOSE, close));
    let inner = width - 2.0 * PAD;
    let mut sections: Vec<Vec<&'static Field>> = Vec::new();
    for field in all.iter().filter(|field| (field.shown)(&tools)) {
        match sections.last_mut() {
            Some(section) if section[0].section == field.section => section.push(field),
            _ => sections.push(vec![field]),
        }
    }
    // Those of a sound are all of one kind and need no heading.
    let rows = sound.then(|| {
        let shown = all.iter().filter(|field| (field.shown)(&tools));
        shown.map(|field| controls::view(c, field, &tools, inner))
    });
    let sections = (!sound).then_some(sections).into_iter().flatten();
    let sections = sections.enumerate().map(|(i, fields)| {
        let title = fields[0].section;
        let open = c.dock.unfolded(Tool::Image, title);
        panel::section(c, Tool::Image, title, &fields, &tools, open, i, inner)
    });
    let sections = col()
        .w(inner)
        .gap(controls::GAP)
        .children(rows.into_iter().flatten())
        .children(sections);
    // A locked one shows what it is set to, and how to get at it.
    let locked = object.locked.then(|| {
        row()
            .key("image-locked")
            .w(inner)
            .h(LOCKED)
            .pl(10.0)
            .pr(6.0)
            .gap(8.0)
            .items_center()
            .radius(10.0)
            .fill(t.highlight.alpha(0.05))
            .child(line_icon(icons::action(Action::Lock), 14.0, t.quiet))
            .child(
                words(
                    if sound {
                        tr!("tools.speech.this_sound_is_locked")
                    } else {
                        tr!("tools.image.edit.this_image_is_locked")
                    },
                    12.5,
                    t.quiet,
                )
                .grow(1.0),
            )
            .child(
                pressable("image-unlock", tr!("layers.panel.unlock"), t, |c, _| {
                    Action::Lock.run(c)
                })
                .h(28.0)
                .px(10.0)
                .radius(8.0)
                .child(words(tr!("layers.panel.unlock"), 12.5, t.ink)),
            )
    });
    let body = col()
        .key("image-fields")
        .size(width, height - HEADER)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(16.0)
        .child(
            col()
                .w(width)
                .px(PAD)
                .pb(PAD)
                .gap(8.0)
                .children(locked)
                .child(if object.locked {
                    sections.disabled(true).opacity(0.45)
                } else {
                    sections
                }),
        );
    Some(
        card("image-panel", [width, height], 18.0, t)
            .role("region")
            .label(title)
            .absolute(x, y)
            .instant_changes()
            .on_escape(close)
            .transition(
                Transition::scale(0.97)
                    .combined(Transition::opacity())
                    .paced(SETTLE.of(Set::Menus), SETTLED),
            )
            .child(col().size(width, height).child(header).child(body)),
    )
}
