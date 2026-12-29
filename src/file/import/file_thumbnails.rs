//! Files and folders as what they hold: the first page over the others, and folders with some of
//! their papers looking out. Everything in them is really there.

use crate::app_settings::categories::ALERT;
use crate::export::choices::Format;
use crate::export::preview_pane::paper;
use crate::interface::dialog_controls::icon;
use crate::interface::dialog_parts::{Icon, SMALL};
use crate::interface::format_logos::logo;
use crate::interface::motion::{HOVER, Paced, SLIDE};
use crate::interface::panel_controls::label;
use crate::interface::surfaces;
use crate::interface::theme::area::Area;
use rune::image::Image;
use rune::{Color, El, Shape, Transition, el, row};

const CLOUD: Icon = &["M7 18h10a4 4 0 0 0 .6-7.95A6 6 0 0 0 6.1 11.1 3.5 3.5 0 0 0 7 18z"];
/// How far each sheet in a pile lies beside the one over it.
const STEP: f32 = 4.0;
/// The shape of a sheet that has not been seen, wide by high.
const BLANK: f32 = 0.77;

/// What shows of a file.
pub enum Sheet<'a> {
    Page(&'a (Image, [f64; 2])),
    /// Nothing yet, or nothing without asking, with a mark in its place.
    Blank(El),
    /// It cannot be read.
    Broken,
}

fn page((image, size): &(Image, [f64; 2]), room: [f32; 2], a: &Area) -> (El, [f32; 2]) {
    let scale = (f64::from(room[0]) / size[0].max(1.0)).min(f64::from(room[1]) / size[1].max(1.0));
    let shown = size.map(|v| ((v * scale) as f32).max(1.0));
    let image = el()
        .absolute(0.0, 0.0)
        .size(shown[0], shown[1])
        .pixels(image.pixels());
    (paper(shown, Some(image), a), shown)
}

fn blank([w, h]: [f32; 2], a: &Area) -> El {
    surfaces::floating(el(), 8.0, a)
        .size(w, h)
        .radius(3.0)
        // Light enough to stand out from a picked card.
        .fill(a.tint(0.5))
        .child(
            el().absolute(0.0, 0.0)
                .size(w, h)
                .radius(3.0)
                .fill(a.highlight.alpha(0.12))
                .border(1.0, a.highlight.alpha(0.20)),
        )
}

/// A sheet further down in a pile, which looks out beside and below the one on top.
pub fn under(i: usize, size: [f32; 2], a: &Area) -> El {
    let by = STEP * (i + 1) as f32;
    surfaces::floating(el(), 8.0, a)
        .size(size[0], size[1])
        // Paper in the shade.
        .fill(Color::WHITE.mix(a.deep, 0.4))
        .border(1.0, a.shadow.alpha(0.2))
        .key(format!("under-{i}"))
        .offset(by, by)
        .a11y_hidden()
}

/// A file as its first page, on top of the others it has.
pub fn file(room: [f32; 2], sheet: Sheet, count: usize, away: bool, a: &Area) -> El {
    let whole = [room[1] * BLANK, room[1]];
    let (key, sheet, [w, h]) = match sheet {
        Sheet::Page(first) => {
            let (sheet, size) = page(first, room, a);
            ("page", sheet, size)
        }
        Sheet::Blank(mark) => ("blank", blank(whole, a).center().child(mark), whole),
        Sheet::Broken => ("broken", broken(room[1], a), whole),
    };
    let tag = |inside: El| {
        el().absolute(w - 17.0, h - 14.0)
            .h(21.0)
            .radius(SMALL)
            .min_w(24.0)
            .px(6.0)
            .center()
            .fill(a.deep)
            .border(1.0, a.line())
            .a11y_hidden()
            .child(inside)
    };
    let tag = match count {
        _ if away => Some(tag(icon(CLOUD, 13.0, a.icon))),
        0 | 1 => None,
        _ => Some(tag(label(count.to_string(), 11.5, a.readout))),
    };
    let top = el()
        .key(key)
        .size(w, h)
        .transition(Transition::opacity().paced(SLIDE, HOVER))
        .child(sheet)
        .children(tag);
    el().size(w, h)
        .children(
            (1..count.min(3))
                .rev()
                .map(|i| under(i - 1, [w, h], a).absolute(0.0, 0.0)),
        )
        .child(top)
}

/// A folder with the newest of its papers in it.
pub fn folder([w, h]: [f32; 2], sheets: &[(Image, [f64; 2])], a: &Area) -> El {
    let front = h * 0.62;
    let back = Shape::new()
        .fill_svg(
            "M0 11q0-3 3-3h32q3 0 5 2.500l5 6q2 2.500 5 2.500h47q3 0 3 3v45H0z",
            a.tint(0.34),
        )
        .view_box(100.0, 76.0);
    let inside = sheets.iter().enumerate().rev().map(|(i, sheet)| {
        let (sheet, [wide, _]) = page(sheet, [w * 0.62, h * 0.86], a);
        // The one behind looks out over and beside the first.
        let [x, y] = [[-0.05, 0.12], [0.07, 0.05]][i % 2];
        el().key(format!("inside-{i}"))
            .absolute((w - wide) / 2.0 + x * w, h * y)
            .transition(Transition::opacity().paced(SLIDE, HOVER))
            .child(sheet)
    });
    // Its lower corners are rounder than the upper ones, which are hidden by what is behind them.
    let cover = el()
        .absolute(0.0, h - front)
        .size(w, front)
        .corners([3.0, 3.0, SMALL, SMALL])
        .fill(a.tint(0.5));
    // The papers go down into it and do not come out below.
    let papers = el()
        .absolute(-w * 0.2, -h)
        .size(w * 1.4, h * 2.0)
        .clip_rounded(0.0)
        .child(el().absolute(w * 0.2, h).size(w, h).children(inside));
    el().size(w, h)
        .a11y_hidden()
        .child(el().absolute(0.0, 0.0).size(w, h).shape(back))
        .child(papers)
        .child(cover)
}

/// A sheet as high as `size`, for a file that is damaged.
pub fn broken(size: f32, a: &Area) -> El {
    blank([size * BLANK, size], a)
        .center()
        .a11y_hidden()
        .child(icon(ALERT, size * 0.28, a.warning))
}

/// What can be brought in, where nothing is picked yet.
pub fn samples(a: &Area) -> El {
    let formats = [Format::Excalidraw, Format::Pdf, Format::Tldraw];
    let sheets = formats.map(|format| {
        blank([64.0, 64.0 / BLANK], a)
            .center()
            .child(logo(format, 26.0, a.icon))
    });
    row().gap(12.0).a11y_hidden().children(sheets)
}
