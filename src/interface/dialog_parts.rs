//! What the windows are made of besides the settings' own controls: their corners, titles, fields,
//! buttons and groups. They are pages of the same kind, with a paper and an ink each.

use super::dialog_controls::{button, icon, icon_button, rises};
use crate::canvas::Canvas;
use crate::interface::motion::{COME, CREASE, FOLLOW, HOVER, SLIDE};
use crate::interface::panel_controls::{CHEVRON, CLOSE, label, pressable};
use crate::interface::theme::area::{Area, TRY};
use rune::{Anim, Color, El, TextStyle, Transition, Tx, col, el, row, text};
use std::f32::consts::{FRAC_PI_2, PI};

pub type Icon = &'static [&'static str];

/// The corners of a window, of the panels and controls in it, and of what is small or lies inside one
/// of those. Only switches, knobs, dots and thin bars are round.
pub const ROUND: f32 = 12.0;
pub const PANEL: f32 = 8.0;
pub const SMALL: f32 = 6.0;

/// Height of a field.
pub const FIELD: f32 = 36.0;
/// The bar with the title, as high as the one over what is looked at, and the size of its words.
pub const TITLE: f32 = TOOLS;
pub const NAME: f32 = 20.0;
/// The bar over what is looked at, and the one with the buttons under it.
pub const TOOLS: f32 = 56.0;
pub const FOOT: f32 = 72.0;
/// Around what is looked at.
pub const MARGIN: f32 = 14.0;

/// The bar at the top of a window with its name, as far in as what is under it.
pub fn title(words: &'static str, left: f32, a: &Area) -> El {
    el().h(TITLE).child(
        row()
            .absolute(left, 0.0)
            .h(TITLE)
            .items_center()
            .child(name(words, NAME, a)),
    )
}

/// What a window or a page of it is called.
pub fn name(words: &'static str, size: f32, a: &Area) -> El {
    text(words)
        .role("heading")
        .font(TextStyle::new(size, 600.0).tracking(-size / 70.0))
        .color(a.ink)
}

/// Puts the window away.
pub fn done(key: &'static str, a: &Area, close: fn(&mut Canvas, &mut Tx)) -> El {
    icon_button(key, tr!("common.close"), CLOSE, [36.0, 16.0], a, close).help_keys(["Esc"])
}

/// Equal choices in one box, with a block that slides to the picked one.
pub fn segmented<const N: usize>(
    name: &'static str,
    options: [(&'static str, &'static str); N],
    on: usize,
    width: f32,
    a: &Area,
    pick: impl Fn(&mut Canvas, usize) + Clone + 'static,
) -> El {
    const HIGH: f32 = 28.0;
    let each = (width - 6.0) / N as f32;
    let [_, over, down] = a.control();
    // Other languages need longer words in the same room.
    let widest = options.iter().map(|(_, words)| crate::interface::i18n::width(words, 12.5));
    let share = (each - 8.0) / widest.fold(1.0, f32::max);
    let size = (12.5 * share).clamp(10.0, 12.5);
    let options = options.into_iter().enumerate().map(|(i, (key, words))| {
        let pick = pick.clone();
        let picked = i == on;
        pressable(key, words, a, move |c, _| pick(c, i))
            .role("radio")
            .checked(picked)
            .size(each, HIGH)
            .radius(SMALL)
            .center()
            .hover_fill(if picked { Color::TRANSPARENT } else { over })
            .press_fill(if picked { Color::TRANSPARENT } else { down })
            .child(
                text(words)
                    .font(TextStyle::new(size, 520.0))
                    .shrink()
                    .truncate()
                    .color(if picked { a.ink } else { a.quiet })
                    .motion(HOVER.spring()),
            )
    });
    el().role("radiogroup")
        .label(name)
        .focus_group()
        .size(width, HIGH + 6.0)
        .radius(PANEL)
        .fill(a.sunk(0.24))
        .child(
            el().absolute(3.0, 3.0)
                .size(each, HIGH)
                .radius(SMALL)
                .fill(a.picked()[0])
                .offset(each * on as f32, 0.0)
                .offset_motion(SLIDE)
                .pixel_snap_offset(false),
        )
        .child(row().absolute(3.0, 3.0).children(options))
}

/// The look of a box that something is typed in: whether it has the keyboard, and whether what is
/// in it makes sense.
pub fn framed(control: El, typing: bool, ok: bool, a: &Area) -> El {
    let [line, over] = match (ok, typing) {
        (false, _) => [a.danger; 2],
        (true, true) => [a.focus; 2],
        _ => [a.line(), a.edge()],
    };
    control
        .radius(PANEL)
        .fill(a.sunk(0.24))
        .border(1.0, line)
        .hover_border(over)
}

/// The box something is typed in or picked from.
pub fn field(control: El, width: f32, a: &Area) -> El {
    let control = control.size(width, FIELD).px(12.0).gap(8.0).items_center();
    framed(control, false, true, a)
}

/// What is picked from a list that hangs from it, and a quieter detail.
#[allow(clippy::too_many_arguments)]
pub fn dropdown(
    key: impl Into<String>,
    name: &'static str,
    picked: String,
    detail: String,
    width: f32,
    open: bool,
    a: &Area,
    press: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    let button = pressable(key, format!("{name}: {picked}"), a, press);
    let button = field(button, width, a)
        .expanded(open)
        .hover_fill(a.sunk(0.24))
        .press_fill(a.sunk(0.34));
    let button = if open {
        button.border(1.0, a.edge())
    } else {
        button
    };
    button
        .child(
            text(picked)
                .font(TextStyle::new(13.5, 500.0))
                .color(a.ink)
                .grow(1.0)
                .shrink()
                .truncate(),
        )
        .child(label(detail, 12.5, a.quiet))
        .child(
            icon(CHEVRON, 15.0, a.icon)
                .rotate(if open { PI } else { 0.0 })
                .rotate_motion(FOLLOW),
        )
}

/// Lights up what is picked.
pub fn marked(control: El, on: bool, a: &Area) -> El {
    if !on {
        return control;
    }
    let [picked, over] = a.picked();
    control.fill(picked).hover_fill(over).press_fill(picked)
}

/// One of a few that can be on, by itself or instead of the others.
pub fn chip(
    key: impl Into<String>,
    name: &'static str,
    on: bool,
    a: &Area,
    press: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    let chip = pressable(key, name, a, press)
        .checked(on)
        .h(32.0)
        .center()
        .radius(PANEL)
        .border(1.0, if on { a.edge() } else { a.line() });
    marked(chip, on, a)
}

/// A button beside the main one.
pub fn soft(
    key: &'static str,
    words: &'static str,
    a: &Area,
    press: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    button(key, words, a, press).h(38.0).px(17.0)
}

/// The button that does what the window is for.
pub fn main_button(
    key: &'static str,
    words: String,
    a: &Area,
    press: fn(&mut Canvas, &mut Tx),
) -> El {
    let [rest, over, down] = a.main();
    pressable(key, words.trim_end_matches('…').to_owned(), a, press)
        .press_on_return()
        .focus_ring(2.0, 2.0, a.focus)
        .h(38.0)
        .px(22.0)
        .center()
        .radius(PANEL)
        .fill(rest)
        .hover_fill(over)
        .press_fill(down)
        .child(text(words).font(TextStyle::new(13.5, 600.0)).color(a.deep))
}

/// Dark ground to look at pages on. What is drawn on it fills it.
pub fn desk(size: [f32; 2], a: &Area) -> El {
    el().size(size[0], size[1])
        .radius(PANEL)
        .clip_rounded(PANEL)
        // Its words are in the window's colours.
        .fill(Color::srgb(TRY[usize::from(!a.is_bright())]))
        .border(1.0, a.line())
}

/// Where the desk is, with what belongs to it.
pub fn pane(width: f32, height: f32, a: &Area) -> El {
    col().size(width, height).fill(a.sunk(0.17))
}

/// Settings that belong together: a name on the paper, and under it a tray that folds.
pub struct Group {
    /// What it is remembered by once folded or unfolded.
    pub id: String,
    pub name: &'static str,
    pub icon: Icon,
    /// What is set in it, in a word or two.
    pub note: String,
    pub open: bool,
    pub lines: Vec<El>,
}

/// The room at the sides of a tray.
const SIDE: f32 = 14.0;

/// Width of what a group holds, in one `width` wide.
pub fn inside(width: f32) -> f32 {
    width - 2.0 * SIDE
}

impl Group {
    /// The `order`th of them.
    pub fn view(self, order: usize, width: f32, a: &Area) -> El {
        let Self { id, open, .. } = self;
        let turn = id.clone();
        let head = pressable(format!("fold-{id}"), self.name, a, move |c, _| {
            c.app_shell.turn(&turn);
        })
        .expanded(open)
        .size(width, 34.0)
        .px(8.0)
        .gap(10.0)
        .radius(SMALL)
        .child(icon(self.icon, 16.0, a.icon))
        .child(
            text(self.name)
                .font(TextStyle::new(15.0, 600.0).tracking(-0.1))
                .color(a.ink)
                .grow(1.0),
        )
        .child(label(self.note, 12.5, a.quiet))
        .child(
            icon(CHEVRON, 14.0, a.quiet)
                .rotate(if open { 0.0 } else { -FRAC_PI_2 })
                .rotate_motion(FOLLOW),
        );
        let tray = col()
            .w(width)
            .mt(4.0)
            .px(SIDE)
            .pt(13.0)
            .pb(15.0)
            .gap(13.0)
            .radius(PANEL)
            .fill(a.card())
            .children(self.lines);
        let fold = el()
            .key("fold")
            .w(width)
            .animated_height_auto(open, CREASE)
            .child(tray);
        let fold = if open {
            fold
        } else {
            fold.inert().a11y_hidden()
        };
        col()
            .key(format!("card-{id}"))
            .role("group")
            .label(self.name)
            .w(width)
            .pb(14.0)
            .transition(Transition::offset(0.0, 14.0).combined(Transition::opacity()))
            .transition_motion(COME, Anim::INSTANT)
            .enter_delay(rises(order))
            .child(head)
            .child(fold)
    }
}

/// One line of a list that hangs from a control.
pub fn item(
    key: String,
    name: &str,
    on: bool,
    height: f32,
    a: &Area,
    pick: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    pressable(key, name, a, pick)
        .role("option")
        .checked(on)
        .h(height)
        .px(11.0)
        .gap(11.0)
        .radius(SMALL)
}
