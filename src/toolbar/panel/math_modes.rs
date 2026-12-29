//! The switch between what the Math tool does, and the reader of handwriting it can use.

use crate::app::features;
use crate::canvas::Canvas;
use crate::file::import;
use crate::interface::icons;
use crate::interface::icons::line_icon;
use crate::interface::motion::{GLIDE, HOVER, PRESS, RELEASE};
use crate::interface::panel_controls::{hairline, picked_fill, pressable, well};
use crate::interface::surfaces::words;
use crate::interface::theme::Theme;
use crate::math::recognition;
use crate::toolbar::controls::{self, RADIUS};
use crate::tools::kept_settings::SIDE;
use crate::tools::tool_options::Tools;
use crate::tools::{Side, Source, math};
use rune::{El, col, el, row};

/// The setting for how formulas come about.
pub(super) const MODE: &str = "math.source";

/// What the tool does. For writing formulas there are three ways, and what the two that read need.
pub(super) fn modes(c: &Canvas, tools: &Tools, width: f32) -> El {
    let t = c.theme();
    let now = &tools.math;
    let sides = Side::ALL.iter().map(|side| icons::side(*side)).collect();
    let sides = ways(
        SIDE,
        tr!("toolbar.panel.what_it_does"),
        Side::NAMES,
        sides,
        now.side as usize,
        width,
        t,
    );
    let typing = now.side == Side::Typing;
    let modes = typing.then(|| {
        let modes = Source::ALL
            .iter()
            .map(|source| icons::source(*source))
            .collect();
        ways(
            MODE,
            tr!("tools.mode"),
            Source::NAMES,
            modes,
            now.source as usize,
            width,
            t,
        )
    });
    col()
        .key("math-modes")
        .w(width)
        .gap(8.0)
        .children(sides)
        .children(modes.flatten())
        .children((typing && now.source != Source::Latex).then(|| recognizer(c, width)))
}

/// A setting as large choices next to each other, each with its icon. Nothing if there is no
/// choice.
fn ways(
    id: &'static str,
    label: &'static str,
    names: &'static [&'static str],
    marks: Vec<icons::Icon>,
    now: usize,
    width: f32,
    t: &Theme,
) -> Option<El> {
    const HIGH: f32 = 44.0;
    let field = crate::tools::field(id)?;
    let offered: Vec<usize> = (0..names.len()).filter(|i| features::owners::offers(field, *i)).collect();
    if offered.len() < 2 {
        return None;
    }
    let place = offered.iter().position(|i| *i == now).unwrap_or(0);
    let each = (width - 4.0) / offered.len() as f32;
    let all = names
        .iter()
        .zip(marks)
        .enumerate()
        .filter(|(i, _)| offered.contains(i))
        .map(|(i, (&name, mark))| {
            let on = i == now;
            let color = if on { t.ink } else { t.icon };
            pressable(
                format!("mode-{name}"),
                crate::interface::i18n::label(name),
                t,
                move |c, _| controls::change(c, field, &crate::tools::Value::Pick(i)),
            )
            .role("radio")
            .checked(on)
            .size(each, HIGH - 4.0)
            .center()
            .gap(8.0)
            .radius(RADIUS - 2.0)
            .press_scale(0.96)
            .press_motion(PRESS, RELEASE)
            .child(line_icon(mark, 16.0, color))
            .child(words(crate::interface::i18n::label(name), 12.5, color).motion(HOVER.spring()))
        });
    let strip = el()
        .key(format!("set-{id}"))
        .role("radiogroup")
        .label(label)
        .focus_group()
        .size(width, HIGH)
        .radius(RADIUS)
        .fill(well(t))
        .border(1.0, hairline(t))
        .child(
            el().absolute(2.0, 2.0)
                .size(each, HIGH - 4.0)
                .radius(RADIUS - 2.0)
                .fill(picked_fill(t)[0])
                .offset(each * place as f32, 0.0)
                .offset_motion(GLIDE)
                .pixel_snap_offset(false),
        )
        .child(row().absolute(2.0, 2.0).children(all));
    Some(strip)
}

/// Whether what reads formulas is on this computer, and what can be done about that.
fn recognizer(c: &Canvas, width: f32) -> El {
    let t = c.theme();
    let size = import::weight(recognition::MODEL.size());
    let button = |key: &'static str, word: &'static str, press: fn(&mut Canvas)| {
        pressable(key, word, t, move |c, _| press(c))
            .h(26.0)
            .px(10.0)
            .radius(8.0)
            .center()
            .fill(t.highlight.alpha(0.07))
            .press_scale(0.95)
            .press_motion(PRESS, RELEASE)
            .child(words(word, 12.0, t.ink))
    };
    let told = |line: String| {
        words(line, 12.0, t.quiet)
            .grow(1.0)
            .shrink()
            .truncate()
            .role("status")
    };
    let line = row()
        .key("math-recognizer")
        .w(width)
        .px(10.0)
        .gap(10.0)
        .items_center();
    if math::fetching(c) {
        let bar = c.loader.progress(math::FETCH, (width - 100.0).max(60.0), t);
        return line.h(40.0).child(bar).child(el().grow(1.0)).child(button(
            "math-fetch-stop",
            tr!("common.cancel"),
            math::stop_fetching,
        ));
    }
    if recognition::MODEL.here() {
        return line
            .h(28.0)
            .child(told(tr!(
                "toolbar.panel.reads_on_this_computer_size",
                size = size
            )))
            .child(button("math-fetch-forget", tr!("common.delete"), |c| {
                if recognition::MODEL.forget().is_err() {
                    c.say(tr!("toolbar.panel.the_recognizer_is_in_use_try_again"));
                }
            }));
    }
    line.h(28.0)
        .child(told(tr!(
            "toolbar.panel.reading_formulas_needs_a_download_of_size",
            size = size
        )))
        .child(button(
            "math-fetch",
            tr!("settings.rows.download"),
            math::fetch,
        ))
}
