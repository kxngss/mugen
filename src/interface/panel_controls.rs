//! The square controls of the settings panel.

use crate::app_settings::Set;
use crate::canvas::Canvas;
use crate::interface::icons::line_icon;
use crate::interface::motion::{self, ENTER, Paced};
pub use crate::interface::motion::{HOVER, LEAVE, SLIDE};
use crate::interface::pointers::dress;
use crate::interface::theme::Theme;
use rune::{
    Align, Anim, Color, Cursor, El, Gradient, TextStyle, Transition, Tx, col, el, row, text,
};
use std::f32::consts::PI;

pub const CLOSE: &[&str] = &["M18 6 6 18M6 6l12 12"];
pub const CHECK: &[&str] = &["M20 6 9 17l-5-5"];
pub const CHEVRON: &[&str] = &["m6 9 6 6 6-6"];
// Lucide's `list-chevrons-up-down` and `list-chevrons-down-up`.
pub const UNFOLD_ALL: &[&str] = &["M3 5h8M3 12h8M3 19h8", "m15 8 3-3 3 3", "m15 16 3 3 3-3"];
pub const FOLD_ALL: &[&str] = &["M3 5h8M3 12h8M3 19h8", "m15 5 3 3 3-3", "m15 19 3-3 3 3"];
pub const RESET: &[&str] = &[
    "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8",
    "M3 3v5h5",
];
pub const TURN: &[&str] = &[
    "M12 5H6a2 2 0 0 0-2 2v3",
    "m9 8 3-3-3-3",
    "M4 14v4a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-2",
];
pub const LINK: &[&str] = &[
    "M9 17H7A5 5 0 0 1 7 7h2",
    "M15 7h2a5 5 0 1 1 0 10h-2",
    "M8 12h8",
];
pub const UNLINK: &[&str] = &["M15 7h2a5 5 0 0 1 0 10h-2m-6 0H7A5 5 0 0 1 7 7h2"];
pub const KEEP: &[&str] = &[
    "m19 21-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v16z",
    "M12 7v6",
    "M15 10H9",
];
pub const PENCIL: &[&str] = &[
    "M21.17 6.81a1 1 0 0 0-3.99-3.98L3.84 16.17a2 2 0 0 0-.5.83l-1.32 4.35a.5.5 0 0 0 .62.62l4.35-1.32a2 2 0 0 0 .83-.5z",
    "m15 5 4 4",
];
pub const BIN: &[&str] = &[
    "M3 6h18",
    "M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6",
    "M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2",
    "M10 11v6",
    "M14 11v6",
];
pub const FIT: &[&str] = &[
    "M8 3H5a2 2 0 0 0-2 2v3",
    "M21 8V5a2 2 0 0 0-2-2h-3",
    "M3 16v3a2 2 0 0 0 2 2h3",
    "M16 21h3a2 2 0 0 0 2-2v-3",
];
pub const LAYERS: &[&str] = &[
    "M12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83z",
    "M22 12.65l-9.17 4.16a2 2 0 0 1-1.66 0L2 12.65",
    "M22 17.65l-9.17 4.16a2 2 0 0 1-1.66 0L2 17.65",
];

/// Height of a field, a dropdown and a segmented switch.
pub const CONTROL: f32 = 36.0;

pub fn hairline(t: &Theme) -> Color {
    t.highlight.alpha(0.10)
}

/// Fill of a control at rest.
pub fn well(t: &Theme) -> Color {
    t.highlight.alpha(0.035)
}

/// Fill of what is picked or can be saved, and the same hovered and pressed. The panel's controls
/// are plain greys: colour belongs to the page.
pub fn picked_fill(t: &Theme) -> [Color; 3] {
    [0.17, 0.22, 0.13].map(|light| t.highlight.alpha(light))
}

/// Border of a control whose menu is open.
pub fn open_line(t: &Theme) -> Color {
    t.highlight.alpha(0.34)
}

/// Lets light fall into a control's box: a little darker under its top edge.
pub fn sunk(control: El, t: &Theme) -> El {
    control.child(
        el().absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .linear_gradient(
                PI,
                [
                    (0.0, t.shadow.alpha(0.22)),
                    (0.35, t.shadow.alpha(0.05)),
                    (1.0, t.shadow.alpha(0.0)),
                ],
            )
            .a11y_hidden(),
    )
}

pub fn label(words: impl Into<String>, size: f32, color: Color) -> El {
    text(words.into())
        .font(TextStyle::new(size, 480.0).features("'tnum' 1"))
        .color(color)
}

/// Headlines are lit from above.
pub fn headline(t: &Theme) -> Gradient {
    Gradient::linear(PI, [(0.25, t.ink), (1.0, t.readout.mix(t.quiet, 0.6))])
}

/// Words that dissolve into the next ones when they change. The parent sets the width.
pub fn changing(words: impl Into<String>, size: f32, color: Color, align: Align) -> El {
    let words = words.into();
    el().h(size + 6.0).clip_x().child(
        label(words.clone(), size, color)
            .key(words)
            .absolute(0.0, 0.0)
            .w_full()
            .align(align)
            .truncate()
            .transition(Transition::blur_replace().paced(HOVER, HOVER)),
    )
}

/// Anything that can be pressed: focus ring, cursor and square hover light.
pub fn pressable(
    key: impl Into<String>,
    name: impl Into<String>,
    t: &Theme,
    press: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    row()
        .key(key.into())
        .role("button")
        .label(name.into())
        .focusable(true)
        .hit()
        .focus_ring(1.5, -1.5, t.focus)
        .cursor(dress(Cursor::Pointer))
        .items_center()
        .hover_fill(t.highlight.alpha(0.08))
        .press_fill(t.highlight.alpha(0.13))
        // The light is there at once, or it trails behind the pointer.
        .hover_motion(Anim::INSTANT, LEAVE)
        .on_press(press)
}

pub fn icon_button(
    key: impl Into<String>,
    name: impl Into<String>,
    icon: &'static [&'static str],
    size: f32,
    t: &Theme,
    press: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    let name = name.into();
    pressable(key, name.clone(), t, press)
        .size(size, size)
        .center()
        .help(name)
        .child(line_icon(icon, 16.0, t.icon))
}

/// Dims a control and takes it out of reach.
pub fn off(control: El, when: bool) -> El {
    if when {
        control
            .disabled(true)
            .focusable(false)
            .cursor(dress(Cursor::Default))
            .opacity(0.35)
    } else {
        control
    }
}

/// Equal choices in one box, with a solid block that slides to the picked one.
pub fn segmented<const N: usize>(
    name: &'static str,
    options: [(&'static str, &'static str); N],
    on: usize,
    size: [f32; 2],
    t: &Theme,
    pick: impl Fn(&mut Canvas, usize) + Clone + 'static,
) -> El {
    let [width, height] = size;
    let each = (width - 6.0) / N as f32;
    sunk(el(), t)
        .role("radiogroup")
        .label(name)
        .focus_group()
        .size(width, height)
        .fill(well(t))
        .border(1.0, hairline(t))
        .child(
            el().absolute(3.0, 3.0)
                .size(each, height - 6.0)
                .fill(picked_fill(t)[0])
                .offset(each * on as f32, 0.0)
                .offset_motion(SLIDE)
                .pixel_snap_offset(false),
        )
        .child(
            row()
                .absolute(3.0, 3.0)
                .size(width - 6.0, height - 6.0)
                .children(options.into_iter().enumerate().map(|(i, (key, words))| {
                    let pick = pick.clone();
                    let picked = i == on;
                    let button = pressable(key, words, t, move |c, _| pick(c, i))
                        .role("radio")
                        .checked(picked)
                        .size(each, height - 6.0)
                        .center()
                        .child(
                            text(words)
                                .font(TextStyle::new(13.0, 540.0))
                                .color(if picked { t.ink } else { t.icon })
                                .motion(HOVER.spring()),
                        );
                    if picked {
                        button
                            .hover_fill(Color::TRANSPARENT)
                            .press_fill(Color::TRANSPARENT)
                    } else {
                        button
                    }
                })),
        )
}

/// The box of a dropdown: what is picked, a quieter detail, and a chevron that turns as it opens.
#[allow(clippy::too_many_arguments)]
pub fn dropdown(
    key: &'static str,
    name: &'static str,
    picture: Option<El>,
    picked: String,
    detail: String,
    size: [f32; 2],
    open: bool,
    t: &Theme,
    press: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    sunk(pressable(key, format!("{name}: {picked}"), t, press), t)
        .expanded(open)
        .size(size[0], size[1])
        .px(if picture.is_some() { 6.0 } else { 11.0 })
        .gap(10.0)
        .fill(if open {
            t.highlight.alpha(0.08)
        } else {
            well(t)
        })
        .border(1.0, if open { open_line(t) } else { hairline(t) })
        .children(picture)
        .child(
            text(picked)
                .font(TextStyle::new(13.5, 520.0))
                .color(t.ink)
                .grow(1.0)
                .shrink()
                .truncate(),
        )
        .child(label(detail, 12.0, t.quiet))
        .child(
            line_icon(CHEVRON, 15.0, t.icon)
                .rotate(if open { PI } else { 0.0 })
                .rotate_motion(SLIDE),
        )
}

/// A titled group. Groups settle in one after another as the panel opens.
pub fn section(key: &'static str, order: usize) -> El {
    col()
        .key(key)
        .gap(10.0)
        .transition(
            Transition::offset(
                if crate::interface::layout::Corner::now().right() {
                    18.0
                } else {
                    -18.0
                },
                0.0,
            )
            .combined(Transition::opacity())
            .paced(ENTER, LEAVE),
        )
        .enter_delay(motion::delay(Set::Panel, 0.05 + 0.035 * order as f32))
}
