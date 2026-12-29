//! The window: the formats and what there is to choose on the left, the pages on the right, and under
//! them what will be written.

use super::choices::{Format, Which};
use super::preview_pane::{self, REAL};
use super::{
    CLOSE as DONE, Dialog, GO, Menu, area, cancel, close, go, menus, option_cards, shown, tell,
};
use crate::app::features;
use crate::app::titlebar::BAND;
use crate::app_settings::Set;
use crate::canvas::Canvas;
use crate::interface::dialog_controls::{icon_button, raised};
use crate::interface::dialog_frame::Window;
use crate::interface::dialog_parts::{
    FOOT, MARGIN, NAME, SMALL, TITLE, TOOLS, desk, done, inside, main_button, name, pane,
    segmented, soft, title,
};
use crate::interface::motion::{FALL, HOVER, Paced};
use crate::interface::panel_controls::{label, off, pressable};
use crate::interface::theme::area::Area;
use rune::{Align, El, LiveRegion, ScrollSpec, Side, TextStyle, Transition, col, el, row, text};

const WIDTH: f32 = 1320.0;
const HEIGHT: f32 = 900.0;
/// The settings beside the pages.
const COLUMN: f32 = 340.0;
/// Below this width the window shows one of the two at a time.
const BOTH: f32 = 780.0;
/// The least width with room for the formats in a rail of their own.
const RAILED: f32 = 960.0;
/// The top of a narrow window, and the bar over the pages in one.
const HEADER: f32 = 64.0;
const SLIM: f32 = 48.0;
const PAD: f32 = 18.0;
const DIALOG: &str = "export";

const LEFT: &[&str] = &["m15 18-6-6 6-6"];
const RIGHT: &[&str] = &["m9 18 6-6-6-6"];
const MINUS: &[&str] = &["M5 12h14"];
const PLUS: &[&str] = &["M5 12h14M12 5v14"];

/// The window's sizes for one size of the app.
struct Plan {
    rect: [f32; 4],
    both: bool,
    rail: bool,
    column: f32,
    /// Around the settings.
    pad: f32,
}

impl Plan {
    fn new(window: (f32, f32)) -> Self {
        let rect = placed(window, [WIDTH, HEIGHT]);
        let width = rect[2];
        let both = width >= BOTH;
        Self {
            rect,
            both,
            rail: width >= RAILED,
            column: if both { COLUMN } else { width },
            pad: if width < 420.0 { 10.0 } else { PAD },
        }
    }

    fn field(&self) -> f32 {
        self.column - 2.0 * self.pad
    }
}

/// Where a window goes that covers most of the app, at most `most`.
pub fn placed((w, h): (f32, f32), most: [f32; 2]) -> [f32; 4] {
    let margin = if w < 860.0 || h < 560.0 { 8.0 } else { 24.0 };
    let width = (w - 2.0 * margin).clamp(0.0, most[0]);
    let height = (h - BAND - 4.0 - margin).clamp(0.0, most[1]);
    [
        ((w - width) / 2.0).round(),
        ((h - height) / 2.0).max(BAND + 4.0).round(),
        width,
        height,
    ]
}

pub fn view(c: &Canvas, window: (f32, f32)) -> Option<El> {
    let dialog = shown(c)?;
    let a = &area();
    let plan = Plan::new(window);
    let [_, _, width, height] = plan.rect;
    let busy = dialog.job.is_some();
    // Nothing can be changed under files that are being written.
    let held = |part: El| {
        let part = part
            .opacity(if busy { 0.45 } else { 1.0 })
            .opacity_motion(HOVER);
        if busy { part.inert() } else { part }
    };
    let content = if plan.both {
        let rail = plan.rail.then(|| {
            let all = option_cards::formats(dialog, None, a);
            col()
                .key("export-rail")
                .size(option_cards::RAIL, height)
                .pt(PAD)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(all)
        });
        let left = COLUMN + if plan.rail { option_cards::RAIL } else { 0.0 };
        let wide = width - left;
        let high = (height - TOOLS - FOOT).max(0.0);
        let options = col()
            .size(COLUMN, height)
            .child(title(tr!("file.export"), PAD, a))
            .child(settings(c, dialog, &plan, height - TITLE, a));
        row()
            .child(held(row().children(rail).child(options)))
            .child(
                pane(wide, height, a)
                    .child(tools(dialog, wide, true, a))
                    .child(held(pages(c, dialog, [wide, high], a)))
                    .child(footer(c, dialog, wide, PAD, a)),
            )
    } else {
        let high = (height - HEADER - FOOT).max(0.0);
        let middle = if dialog.settings {
            settings(c, dialog, &plan, high, a)
        } else {
            let desk = [width, (high - SLIM).max(0.0)];
            pane(width, high, a)
                .child(tools(dialog, width, false, a))
                .child(pages(c, dialog, desk, a))
        };
        col()
            .child(header(dialog, &plan, a))
            .child(held(middle))
            .child(footer(c, dialog, width, plan.pad, a))
    };
    let shell = Window {
        key: DIALOG,
        name: tr!("file.export"),
        way: &c.export_shell.way,
        open: c.export.is_some(),
        rect: plan.rect,
        content,
    };
    Some(shell.view(c, window, a))
}

/// The top of a narrow window, which shows the settings or the pages.
fn header(dialog: &Dialog, plan: &Plan, a: &Area) -> El {
    let options = [
        ("export-show-settings", tr!("settings.title")),
        ("export-show-pages", tr!("export.window.preview")),
    ];
    let on = usize::from(!dialog.settings);
    let which = segmented(tr!("export.window.show"), options, on, 172.0, a, |c, i| {
        tell(c, |dialog| {
            dialog.settings = i == 0;
            dialog.menu = None;
        });
    });
    row()
        .size(plan.rect[2], HEADER)
        .pl(plan.pad)
        .pr(10.0)
        .gap(8.0)
        .items_center()
        .child(name(tr!("file.export"), NAME, a).grow(1.0))
        .child(which)
        .child(done(DONE, a, close))
}

/// The pages on their desk.
fn pages(c: &Canvas, dialog: &Dialog, [w, h]: [f32; 2], a: &Area) -> El {
    let size = [(w - 2.0 * MARGIN).max(0.0), h];
    let stage = preview_pane::view(c, dialog, size, a);
    row()
        .px(MARGIN)
        .child(desk(size, a).key("export-desk").child(stage))
}

/// How the pages are looked at.
fn tools(dialog: &Dialog, width: f32, closes: bool, a: &Area) -> El {
    let look = &dialog.look;
    let count = dialog.preview.sheets.len();
    let options = [
        ("export-look-page", tr!("settings.page")),
        ("export-look-grid", tr!("paper.grid")),
    ];
    let which = segmented(
        tr!("settings.motion.camera"),
        options,
        usize::from(look.grid),
        120.0,
        a,
        |c, i| {
            tell(c, |dialog| dialog.look.grid = i == 1);
        },
    );
    let step = |key, name, icon, by: isize, end: bool| {
        let button = icon_button(key, name, icon, [32.0, 16.0], a, move |c, _| {
            tell(c, |dialog| dialog.flip(by));
        });
        off(button, end || look.grid)
    };
    let words = match count {
        0 => String::new(),
        _ if look.grid => crate::interface::i18n::count(count, "count.sheet", "count.sheets"),
        _ => tr!(
            "export.window.current_of_count",
            current = look.at + 1,
            count = count
        ),
    };
    let flip = row()
        .items_center()
        .child(step(
            "export-back",
            tr!("sidebar.previous_page"),
            LEFT,
            -1,
            look.at == 0,
        ))
        .child(
            label(words, 12.5, a.readout)
                .w(68.0)
                .align(Align::Center)
                .role("status")
                .live_region(LiveRegion::Polite),
        )
        .child(step(
            "export-next",
            tr!("sidebar.next_page"),
            RIGHT,
            1,
            look.at + 1 >= count,
        ));
    let zoom = |key, name, icon, by: f64, keys: [&'static str; 2]| {
        let button = icon_button(key, name, icon, [32.0, 16.0], a, move |c, _| {
            tell(c, |dialog| dialog.magnify(by, [0.0; 2]));
        });
        off(button.help_keys(keys), look.grid)
    };
    let fits = look.zoom.is_none();
    let percent = (dialog.scale() / REAL * 100.0).round();
    let whole = pressable(
        "export-zoom-fit",
        tr!("export.window.fit_the_page"),
        a,
        |c, _| {
            tell(c, |dialog| {
                dialog.look.zoom = None;
                dialog.look.pan = [0.0; 2];
            });
        },
    )
    .help(tr!("export.window.fit_the_page"))
    .h(32.0)
    .min_w(52.0)
    .px(4.0)
    .radius(SMALL)
    .center()
    .child(label(
        if fits {
            tr!("export.choices.fit").into()
        } else {
            format!("{percent}%")
        },
        12.5,
        a.readout,
    ));
    let zooms = row()
        .items_center()
        .child(zoom(
            "export-zoom-out",
            tr!("toolbar.zoom_out"),
            MINUS,
            0.8,
            ["Ctrl", "-"],
        ))
        .child(off(whole, look.grid))
        .child(zoom(
            "export-zoom-in",
            tr!("toolbar.zoom_in"),
            PLUS,
            1.25,
            ["Ctrl", "+"],
        ));
    let late = dialog
        .late
        .then(|| label(tr!("export.window.updating"), 12.0, a.quiet).key("export-late"));
    // Where there is no room for them, a pinch and the keyboard still zoom.
    let roomy = width >= if closes { 480.0 } else { 440.0 };
    row()
        .size(width, if closes { TOOLS } else { SLIM })
        .pl(MARGIN)
        .pr(10.0)
        .items_center()
        .child(which)
        .child(
            row()
                .grow(1.0)
                .shrink()
                .px(12.0)
                .children(late.filter(|_| width > 600.0)),
        )
        .child(flip)
        .children(roomy.then(|| zooms.ml(8.0)))
        .children(closes.then(|| done(DONE, a, close).ml(8.0)))
}

fn settings(c: &Canvas, dialog: &Dialog, plan: &Plan, high: f32, a: &Area) -> El {
    let wide = plan.field();
    let formats = (!plan.rail).then(|| option_cards::formats(dialog, Some(wide), a));
    let top = col()
        .w(plan.column)
        .px(plan.pad)
        .pb(6.0)
        .gap(10.0)
        .children(formats)
        .children(features::places::has("export-preset").then(|| option_cards::preset(c, dialog, wide, a)));
    let cards = col()
        .w(plan.column)
        .px(plan.pad)
        .pt(10.0)
        .pb(20.0)
        .children(option_cards::cards(c, dialog, wide));
    let list = col()
        .key("export-settings")
        .w(plan.column)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(20.0);
    // In a low window everything scrolls, and otherwise the format stays where it is.
    if high < 380.0 {
        return list.h(high.max(0.0)).child(top).child(cards);
    }
    col()
        .size(plan.column, high)
        .child(top)
        .child(list.grow(1.0).min_h(0.0).child(cards))
}

/// What Export will do, in one line and a quieter one.
fn summary(c: &Canvas, dialog: &Dialog) -> [String; 2] {
    let choices = &dialog.choices;
    let count = dialog.count();
    if dialog.range_is_wrong() {
        return [
            tr!("export.window.which_pages").into(),
            tr!("export.window.the_range_has_pages_this_board_does").into(),
        ];
    }
    if count == 0 {
        let words = tr!("export.window.tick_a_page_or_pick_all_on");
        return [tr!("export.window.no_page_is_picked").into(), words.into()];
    }
    let name = Format::NAMES[choices.format as usize];
    let files = if dialog.apart() { count } else { 1 };
    let on = |info: &&super::preview_images::Info| dialog.picked.get(info.spot.0) == Some(&true);
    let sheets: Vec<_> = dialog.preview.sheets.iter().filter(on).collect();
    let mut first = crate::interface::i18n::count(count, "count.page", "count.pages");
    if choices.format == Format::Pdf && sheets.len() > count {
        first += &tr!(
            "export.window.on_name",
            name = crate::interface::i18n::count(sheets.len(), "count.sheet", "count.sheets")
        );
    }
    let written = if files == 1 {
        tr!("count.format_file", format = name)
    } else {
        tr!("count.format_files", count = files, format = name)
    };
    first += &format!(", {written}");
    let mut parts = Vec::new();
    match choices.format {
        Format::Pdf => {
            let same = sheets
                .windows(2)
                .all(|w| (0..2).all(|i| (w[0].size[i] - w[1].size[i]).abs() < 0.5));
            match sheets.first() {
                Some(sheet) if same => parts.push(preview_pane::told(sheet.size, c.presets.unit())),
                Some(_) => parts.push(tr!("export.window.different_sizes").into()),
                None => {}
            }
            parts.push(tr!("export.groups.dpi_dpi", dpi = choices.dpi));
            if choices.grey {
                parts.push(tr!("export.groups.greyscale").into());
            }
            if choices.outlines {
                parts.push(tr!("export.window.text_as_outlines").into());
            }
        }
        Format::Png => {
            parts.push(tr!("export.groups.dpi_dpi", dpi = choices.dpi));
            if !choices.paper {
                parts.push(tr!("export.window.see_through_background").into());
            }
        }
        Format::Svg => {
            if choices.outlines {
                parts.push(tr!("export.window.text_as_outlines").into());
            }
            if !choices.paper {
                parts.push(tr!("export.window.see_through_background").into());
            }
        }
        Format::Mugen if dialog.whole_board() => {
            parts.push(tr!("export.window.autosave_goes_on_in_this_file").into());
        }
        Format::Markdown | Format::PowerPoint => {}
        Format::Mugen => parts.push(tr!("export.window.a_copy_apart_from_this_board").into()),
        Format::Excalidraw if files == 1 && count > 1 => {
            parts.push(tr!("export.window.all_pages_side_by_side_on_one").into());
        }
        Format::Excalidraw | Format::Tldraw => {
            let changes = dialog.preview.notes.lines().len();
            parts.push(match changes {
                0 => tr!("export.window.everything_stays_as_it_is").into(),
                1 => tr!("export.window.1_thing_changes_listed_on_the_left").into(),
                n => tr!("export.window.n_things_change_listed_on_the_left", n = n),
            });
        }
    }
    if choices.which == Which::Range && !choices.range.is_empty() {
        parts.push(tr!("export.window.pages_name", name = choices.range.trim()));
    }
    [first, parts.join(", ")]
}

fn footer(c: &Canvas, dialog: &Dialog, width: f32, pad: f32, a: &Area) -> El {
    let bar = row()
        .size(width, FOOT)
        .pl(pad)
        .pr(pad.min(16.0))
        .gap(8.0)
        .items_center();
    if let Some(job) = &dialog.job {
        const LINE: f32 = 4.0;
        let share = job.share as f32;
        let stopping = job.watch.stopped();
        let percent = (share * 100.0).floor();
        let words = if stopping {
            tr!("export.window.stopping").into()
        } else {
            tr!("export.window.writing_percent", percent = percent)
        };
        let long = (width - 2.0 * pad - 100.0).max(40.0);
        let line = el()
            .key("export-progress")
            .role("progressbar")
            .label(tr!("file.export"))
            .range_value(f64::from(percent), 0.0, 100.0)
            .size(long, LINE)
            .radius(LINE / 2.0)
            .fill(a.track())
            .child(
                el().absolute(0.0, 0.0)
                    .size(long * share, LINE)
                    .radius(LINE / 2.0)
                    .fill(a.accent)
                    .motion(HOVER.spring()),
            );
        // The number is told by the bar.
        let words = label(words, 13.5, a.ink);
        return bar
            .child(col().w(long).gap(8.0).child(words).child(line))
            .child(el().grow(1.0))
            .child(off(
                soft("export-stop", tr!("common.cancel"), a, |c, _| cancel(c)),
                stopping,
            ));
    }
    let [first, second] = summary(c, dialog);
    let said = !dialog.said.is_empty();
    let second = if said { dialog.said.into() } else { second };
    let words = col()
        .key("export-summary")
        .grow(1.0)
        .shrink()
        .gap(2.0)
        .child(
            text(first)
                .font(TextStyle::new(13.5, 500.0).features("'tnum' 1"))
                .color(a.ink)
                .truncate()
                .role("status")
                .live_region(LiveRegion::Polite),
        )
        .child(
            label(second, 12.0, if said { a.warning } else { a.quiet })
                .truncate()
                .role("status"),
        );
    let main = main_button(GO, tr!("export.window.export").into(), a, go);
    bar.child(words)
        .child(soft("export-cancel", tr!("common.cancel"), a, close))
        .child(off(main, !dialog.ready()))
}

/// The open list, drawn at the window's root so scrolling leaves it whole.
pub fn popup(c: &Canvas, window: (f32, f32)) -> Option<El> {
    let dialog = c.export.as_ref()?;
    let menu = dialog.menu?;
    let a = &area();
    let wide = Plan::new(window).field();
    let (name, content) = match menu {
        Menu::Presets => (
            tr!("export.window.presets"),
            menus::presets(c, dialog, wide, a),
        ),
        Menu::Sheet => (
            tr!("export.window.sheet_size"),
            menus::sheets(dialog, inside(wide), a),
        ),
    };
    Some(
        raised(a)
            .key(format!("{}-popup", menu.key()))
            .role("dialog")
            .label(name)
            .modal(true, |c: &mut Canvas| {
                tell(c, |dialog| {
                    dialog.menu = None;
                    dialog.naming = None;
                });
            })
            .focus_return(menu.key())
            .transition(
                Transition::offset(0.0, -8.0)
                    .combined(Transition::opacity())
                    .paced(HOVER.of(Set::Menus), HOVER),
            )
            .transition_motion(FALL, HOVER.of(Set::Menus))
            .child(content)
            .anchored_fit(menu.key(), Side::Bottom, Align::Start, 4.0),
    )
}
