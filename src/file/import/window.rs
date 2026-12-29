//! The window: places on the left, the files as they look in the middle, and the pages of the
//! picked one on the right.

use super::file_thumbnails::{self, Sheet};
use super::folder_scan::{Entry, Look, MOST, Place};
use super::{FILES, Picker, SEARCH, area, called, close, looking, shown, take, tell, waits};
use crate::app_settings::Set;
use crate::app_settings::categories::SEARCH as LENS;
use crate::canvas::Canvas;
use crate::export::choices::Format;
use crate::export::preview_images::Want;
use crate::export::preview_pane::{paper, told};
use crate::export::window::placed;
use crate::file;
use crate::interface::dialog_controls::{icon, icon_button};
use crate::interface::dialog_frame::Window;
use crate::interface::dialog_parts::{
    FIELD, FOOT, MARGIN, PANEL, SMALL, TITLE, TOOLS, chip, desk, done, framed, main_button, marked,
    pane, segmented, soft, title,
};
use crate::interface::format_logos::logo;
use crate::interface::loading_indicator::Wait;
use crate::interface::motion::{self, HOVER, Paced, SLIDE};
use crate::interface::panel_controls::{label, off, pressable};
use crate::interface::theme::area::Area;
use crate::object::image::art;
use rune::{
    Align, Color, El, GrowthSpec, LiveRegion, ScrollSpec, TextEdit, TextStyle, Transition, Tx, col,
    el, row, text, text_input,
};
use std::path::Path;
use std::time::{Duration, SystemTime};

const WIDTH: f32 = 1240.0;
const HEIGHT: f32 = 860.0;
/// Where the files are, and which of them show.
const BAR: f32 = 44.0;
const KINDS: f32 = 44.0;
const PAD: f32 = 16.0;
const PLACES: f32 = 188.0;
/// The pages of the picked file, and the same in a wide window.
const DETAILS: [f32; 2] = [316.0, 360.0];
/// The least widths with room for them.
const ROOMY: [f32; 2] = [940.0, 1220.0];
const LEAST: f32 = 148.0;
const APART: f32 = 10.0;
/// A card, and the words under its picture.
const CARD: f32 = 206.0;
const WORDS: f32 = 54.0;
/// How long after a place was found its cards count as the first.
const LAID: Duration = Duration::from_millis(250);
pub const GO: &str = "import-go";

pub use crate::interface::dialog_parts::Icon;

pub const CLOCK: Icon = &["M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18zM12 7v5l3.2 2"];
pub const SCREEN: Icon =
    &["M4 4h16a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1zM8.5 20h7M12 16v4"];
pub const PAPERS: Icon =
    &["M14 3H7a1 1 0 0 0-1 1v16a1 1 0 0 0 1 1h10a1 1 0 0 0 1-1V7zM14 3v4h4M9 12h6M9 16h4"];
pub const ARRIVED: Icon = &["M12 4v11M7.5 10.5 12 15l4.5-4.5M4.5 15v4h15v-4"];
pub const BOARD: Icon = &["M4 5h16v14H4zM7.5 15c1.5-5 3-6 3.5-4s-1 4 .5 4 2-3.5 3-3.5.5 2.5 2 2.5"];
pub const DISK: Icon =
    &["M5 5h14l2 8v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-5zM3 13h18M7 16h.1M10.5 16h.1"];
const UP: Icon = &["M12 19V5M6 11l6-6 6 6"];
const LEFT: Icon = &["m15 18-6-6 6-6"];
const RIGHT: Icon = &["m9 18 6-6-6-6"];
const FOLDER: Icon =
    &["M4 5h5l2 2.5h9a1 1 0 0 1 1 1V18a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z"];

pub fn row_key(row: usize) -> String {
    format!("import-row-{row}")
}

pub fn view(c: &Canvas, window: (f32, f32)) -> Option<El> {
    let picker = shown(c)?;
    let a = &area();
    let rect = placed(window, [WIDTH, HEIGHT]);
    let [_, _, width, height] = rect;
    // The pages of the picked file go first when it gets tight, then the names of the places.
    let aside = match width {
        w if w >= ROOMY[1] => Some(DETAILS[1]),
        w if w >= ROOMY[0] => Some(DETAILS[0]),
        _ => None,
    };
    let places = if width >= 700.0 { PLACES } else { 52.0 };
    let middle = width - places - aside.unwrap_or(0.0);
    let high = height - TITLE - if aside.is_none() { FOOT } else { 0.0 };
    let foot = aside.is_none().then(|| {
        row()
            .size(middle, FOOT)
            .px(PAD)
            .gap(8.0)
            .items_center()
            .child(said(told_of(c, picker, true), a).grow(1.0).shrink())
            .children(buttons(picker, a))
    });
    let content = row()
        .child(self::places(picker, [places, height], a))
        .child(
            col()
                .size(middle, height)
                .child(header(picker, middle, aside.is_none(), a))
                .child(files(c, picker, [middle, high.max(0.0)], a))
                .children(foot),
        )
        .children(aside.map(|wide| details(c, picker, [wide, height], a)));
    let shell = Window {
        key: "import",
        name: tr!("file.import"),
        way: &c.import_shell.way,
        open: c.import.is_some(),
        rect,
        content,
    };
    Some(shell.view(c, window, a))
}

fn header(picker: &Picker, width: f32, closes: bool, a: &Area) -> El {
    const TOP: f32 = (TITLE - FIELD) / 2.0;
    /// What the title takes.
    const NAMED: f32 = 128.0;
    let right = if closes { 12.0 + FIELD + 8.0 } else { PAD };
    let wide = (width - NAMED - right).clamp(60.0, 270.0);
    let search = el().absolute(width - right - wide, TOP).size(wide, FIELD);
    let search = framed(search, picker.searching, true, a)
        .motion(HOVER.spring())
        .child(
            icon(LENS, 15.0, a.quiet)
                .absolute(12.0, (FIELD - 15.0) / 2.0)
                .a11y_hidden(),
        )
        .child(
            text_input(&picker.search, TextStyle::new(13.5, 500.0))
                .single_line()
                .key(SEARCH)
                .label(tr!("import.window.search_in_this_place"))
                .placeholder(tr!("common.search"), a.quiet)
                .absolute(26.0, 0.0)
                .size(wide - 34.0, FIELD)
                .padding(9.0)
                .color(a.ink)
                .on_focus_change(|c: &mut Canvas, focused, _: &mut Tx| {
                    tell(c, |picker| picker.searching = focused);
                })
                .on_edit_opt(|c: &mut Canvas| Some(&mut c.import.as_mut()?.search)),
        );
    title(tr!("file.import"), PAD, a)
        .w(width)
        .child(search)
        .children(
            closes.then(|| done("import-close", a, close).absolute(width - 12.0 - FIELD, TOP)),
        )
}

/// Something to go to in the rail, with its name where there is room for that.
fn place(
    key: String,
    name: String,
    drawn: Icon,
    picked: bool,
    width: f32,
    a: &Area,
    press: impl Fn(&mut Canvas, &mut Tx) + 'static,
) -> El {
    let named = width > 60.0;
    let button = pressable(key, name.clone(), a, press)
        .size(width, 40.0)
        .radius(PANEL)
        .gap(11.0)
        .px(if named { 11.0 } else { 0.0 })
        .child(icon(drawn, 17.0, if picked { a.accent } else { a.icon }));
    let button = marked(button, picked, a);
    if !named {
        return button.justify_center().help(name);
    }
    button.child(
        text(name)
            .font(TextStyle::new(14.0, if picked { 600.0 } else { 500.0 }))
            .color(if picked { a.ink } else { a.readout })
            .grow(1.0)
            .shrink()
            .truncate(),
    )
}

fn places(picker: &Picker, [width, high]: [f32; 2], a: &Area) -> El {
    let [left, right] = if width > 100.0 {
        [12.0, 8.0]
    } else {
        [6.0, 6.0]
    };
    let wide = width - left - right;
    // The deepest place the open folder is in.
    let inside = |place: &Place| match (place, &picker.place) {
        (Place::Folder(a), Place::Folder(b)) if b.starts_with(a) => a.components().count(),
        (a, b) if a == b => 1,
        _ => 0,
    };
    let depths = picker.spots.iter().map(|spot| inside(&spot.place));
    let on = depths
        .enumerate()
        .max_by_key(|(i, depth)| (*depth, usize::MAX - i));
    let on = on.filter(|(_, depth)| *depth > 0).map(|(i, _)| i);
    let mut all = Vec::new();
    for (i, spot) in picker.spots.iter().enumerate() {
        let picked = on == Some(i);
        // The disks stand apart from the folders.
        if spot.icon == DISK && i > 0 && picker.spots[i - 1].icon != DISK {
            all.push(
                el().h(1.0)
                    .mx(11.0)
                    .my(8.0)
                    .fill(a.line())
                    .role("separator"),
            );
        }
        let to = spot.place.clone();
        let key = format!("import-place-{i}");
        let go = move |c: &mut Canvas, _: &mut Tx| tell(c, |picker| picker.go(to.clone()));
        let button = place(key, spot.name.clone(), spot.icon, picked, wide, a, go);
        all.push(button.role("radio").checked(picked));
    }
    let browse = place(
        "import-browse".into(),
        tr!("import.window.system_window").into(),
        FOLDER,
        false,
        wide,
        a,
        file::browse,
    );
    let list = col()
        .key("import-places")
        .role("radiogroup")
        .label(tr!("import.window.places"))
        .focus_group()
        .w(wide)
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .children(all);
    col()
        .size(width, high)
        .pl(left)
        // The first is as high up as the title beside it.
        .pt((TITLE - 40.0) / 2.0)
        .pb(MARGIN)
        .gap(4.0)
        .child(list)
        .child(browse)
}

/// Where the files are, with a way to every folder above.
fn crumbs(picker: &Picker, width: f32, a: &Area) -> El {
    let name = |words: String, last: bool| {
        text(words)
            .font(TextStyle::new(13.5, if last { 600.0 } else { 500.0 }))
            .color(if last { a.ink } else { a.quiet })
            .shrink()
            .truncate()
    };
    let line = row().w(width).gap(2.0).items_center();
    let Place::Folder(path) = &picker.place else {
        return line.child(name(tr!("import.recent").into(), true).ml(8.0));
    };
    let above = picker.above();
    let up = off(
        icon_button(
            "import-up",
            tr!("import.window.one_folder_up"),
            UP,
            [32.0, 16.0],
            a,
            |c, _| {
                tell(c, |picker| {
                    if let Some(above) = picker.above() {
                        picker.go(Place::Folder(above));
                    }
                });
            },
        )
        .help_keys(["Backspace"]),
        above.is_none(),
    );
    let all: Vec<&Path> = path.ancestors().collect();
    // As many as there is room for, the last one always.
    let room = ((width - 40.0) / 120.0).clamp(1.0, 4.0) as usize;
    let some = all.into_iter().take(room).enumerate();
    let mut steps: Vec<El> = Vec::new();
    for (i, folder) in some {
        let words = called(folder);
        if i == 0 {
            steps.push(name(words, true).px(6.0));
            continue;
        }
        steps.push(icon(RIGHT, 12.0, a.quiet));
        let to = folder.to_owned();
        let step = pressable(
            format!("import-crumb-{i}"),
            words.clone(),
            a,
            move |c, _| {
                tell(c, |picker| picker.go(Place::Folder(to.clone())));
            },
        );
        steps.push(
            step.h(28.0)
                .px(7.0)
                .radius(SMALL)
                .max_w(130.0)
                .child(name(words, false)),
        );
    }
    line.child(up).children(steps.into_iter().rev())
}

fn files(c: &Canvas, picker: &Picker, [w, h]: [f32; 2], a: &Area) -> El {
    const ORDER: f32 = 140.0;
    let roomy = w >= 380.0;
    let sort = roomy.then(|| {
        segmented(
            tr!("import.window.order"),
            [
                ("import-newest", tr!("import.window.newest")),
                ("import-by-name", tr!("export.groups.name")),
            ],
            usize::from(picker.by_name),
            ORDER,
            a,
            |c, i| tell(c, |picker| picker.by_name = i == 1),
        )
    });
    let taken = if roomy { ORDER + 8.0 } else { 0.0 };
    let bar = row()
        .size(w, BAR)
        .pl(MARGIN)
        .pr(PAD)
        .gap(8.0)
        .items_center()
        .child(crumbs(picker, w - MARGIN - PAD - taken, a))
        .children(sort);
    col()
        .size(w, h)
        .child(bar)
        .child(kinds(picker, w, a))
        .child(shelf(c, picker, [w, (h - BAR - KINDS).max(0.0)], a))
}

/// Which formats show.
fn kinds(picker: &Picker, width: f32, a: &Area) -> El {
    let one = |key: String, name: &'static str, format: Option<Format>| {
        let on = picker.only == format;
        let words = format.is_none() || width >= 590.0;
        let button = chip(key, name, on, a, move |c, _| {
            tell(c, |picker| picker.only = format)
        })
        .role("radio")
        .px(if words { 12.0 } else { 10.0 })
        .gap(7.0)
        .children(format.map(|format| logo(format, 16.0, if on { a.accent } else { a.quiet })))
        .children(words.then(|| {
            text(name)
                .font(TextStyle::new(12.5, 520.0))
                .color(if on { a.ink } else { a.quiet })
                .motion(HOVER.spring())
        }));
        if words { button } else { button.help(name) }
    };
    let formats = Format::read().map(|format| (format, Format::NAMES[format as usize]));
    row()
        .key("import-kinds")
        .role("radiogroup")
        .label(tr!("export.window.show"))
        .focus_group()
        .size(width, KINDS)
        .px(PAD)
        .pb(4.0)
        .gap(5.0)
        .items_center()
        .child(one("import-only-all".into(), tr!("settings.all"), None))
        .children(formats.map(|(format, name)| {
            one(
                format!("import-only-{}", format.ending()),
                name,
                Some(format),
            )
        }))
}

/// How many entries go beside each other, and how large each is.
fn cells(width: f32) -> (usize, [f32; 2]) {
    let room = (width - 2.0 * PAD).max(1.0);
    let columns = (((room + APART) / (LEAST + APART)) as usize).max(1);
    let wide = ((room + APART) / columns as f32 - APART).floor().max(1.0);
    (columns, [wide, CARD])
}

fn shelf(c: &Canvas, picker: &Picker, [w, h]: [f32; 2], a: &Area) -> El {
    let (columns, cell) = cells(w);
    picker.columns.set(columns);
    let desk = el()
        .key(FILES)
        .role("listbox")
        .label(tr!("export.groups.files"))
        .focusable(true)
        .focus_ring(1.5, -2.0, a.focus)
        .hit()
        .size(w, h)
        .radius(PANEL)
        .clip_rounded(0.0);
    if picker.shown.is_empty() {
        return desk.child(empty(c, picker, [w, h], a));
    }
    let desk = match picker.index() {
        Some(i) => desk.active_descendant(format!("import-entry-{i}")),
        None => desk,
    };
    let pitch = cell[1] + APART;
    let wide = columns as f32 * (cell[0] + APART) - APART;
    let all = col()
        .key("import-cards")
        .w(wide)
        .growth(GrowthSpec::default())
        .virtual_rows(
            picker.shown.len().div_ceil(columns),
            pitch,
            |_: &Canvas, i| row_key(i).into(),
            move |c: &Canvas, i| {
                let line = row().size(wide, pitch).gap(APART).items_start();
                let Some(picker) = shown(c) else {
                    return line;
                };
                let some = picker.shown.iter().enumerate();
                let some = some.skip(i * columns).take(columns);
                let a = &area();
                line.children(some.map(|(at, entry)| card(c, picker, at, entry, cell, a)))
            },
        );
    // Another place comes in as a whole.
    let place = match &picker.place {
        Place::Recent => "recent".into(),
        Place::Folder(path) => path.to_string_lossy().into_owned(),
    };
    desk.child(
        col()
            .key(format!("import-list-{place}"))
            .absolute(0.0, 0.0)
            .size(w, h)
            .px(PAD)
            .pt(12.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .scroll_edge_fade(20.0)
            // Folders lie further in, and the way up leads out again.
            .transition(
                Transition::scale(if picker.deeper { 0.975 } else { 1.025 })
                    .combined(Transition::opacity())
                    .paced(SLIDE, HOVER),
            )
            .child(all),
    )
}

/// What stands where there are no files.
fn empty(c: &Canvas, picker: &Picker, [w, h]: [f32; 2], a: &Area) -> El {
    let searched = picker.search.text.trim();
    let what = picker.only.map_or(
        tr!("import.window.mugen_pdf_excalidraw_or_tldraw"),
        |format| Format::NAMES[format as usize],
    );
    let mut help = None;
    let [first, second] = match &picker.shelf.list {
        None => match c.loader.wait(&picker.listing()) {
            Wait::Short => return el(),
            wait => [
                tr!("import.window.looking_through_name", name = picker.called()),
                match wait {
                    Wait::Long => tr!("import.window.this_place_takes_its_time_to_answer").into(),
                    _ => String::new(),
                },
            ],
        },
        Some(Err(why)) => [
            tr!("import.window.this_folder_cannot_be_opened").into(),
            why.clone(),
        ],
        Some(Ok(_)) if !searched.is_empty() => {
            help = Some(soft(
                "import-clear",
                tr!("import.window.clear_the_search"),
                a,
                |c, tx| {
                    tell(c, |picker| picker.search = TextEdit::default());
                    tx.focus(SEARCH, tx.focus_visible());
                },
            ));
            [
                tr!(
                    "import.window.nothing_here_is_called_searched",
                    searched = searched
                ),
                tr!(
                    "import.window.only_name_was_searched",
                    name = picker.called()
                ),
            ]
        }
        Some(Ok(all)) => {
            if picker.only.is_some() && !all.is_empty() {
                help = Some(soft(
                    "import-any",
                    tr!("import.window.show_all_formats"),
                    a,
                    |c, tx| {
                        tell(c, |picker| picker.only = None);
                        tx.focus(FILES, tx.focus_visible());
                    },
                ));
            }
            [
                tr!("import.window.nothing_to_import_here").into(),
                tr!("import.window.there_are_no_what_files_in_this", what = what),
            ]
        }
    };
    let thing = match picker.shelf.list {
        None => c.loader.mark(76.0),
        Some(_) => file_thumbnails::folder([116.0, 88.0], &[], a),
    };
    col()
        .size(w, h)
        .px(24.0)
        .gap(6.0)
        .items_center()
        .justify_center()
        .role("status")
        .live_region(LiveRegion::Polite)
        .child(thing.mb(14.0))
        .child(
            text(first)
                .font(TextStyle::new(15.0, 600.0))
                .color(a.ink)
                .align(Align::Center)
                .wrap(),
        )
        .children(
            (!second.is_empty()).then(|| label(second, 13.0, a.quiet).align(Align::Center).wrap()),
        )
        .children(help.map(|button| button.mt(12.0)))
}

/// What is in a folder, in as few words as there is room for.
fn inside(look: Option<Option<&Look>>) -> String {
    match look {
        None => tr!("import.window.folder").into(),
        Some(None) => tr!("import.window.cannot_be_opened").into(),
        Some(Some(look)) => match (look.count, look.folders) {
            (0, 0) => tr!("import.window.nothing_to_import").into(),
            (0, folders) => crate::interface::i18n::count(folders, "count.folder", "count.folders"),
            (files, _) => crate::interface::i18n::count(files, "count.file", "count.files"),
        },
    }
}

/// Pictures are always as large as they get on a card, so other window sizes need no others.
fn side() -> u32 {
    (2.0 * LEAST * art::dense()).ceil() as u32
}

fn card(c: &Canvas, picker: &Picker, at: usize, entry: &Entry, [w, h]: [f32; 2], a: &Area) -> El {
    let on = (picker.picked.as_ref()).is_some_and(|picked| picked.path == entry.path);
    let room = [w - 34.0, h - WORDS - 30.0];
    let look = picker.shelf.look(entry, side());
    let sheets = look.flatten().map_or(&[][..], |look| &look.sheets);
    let picture = match entry.format {
        None => {
            let wide = room[0].min(room[1] * 1.25);
            file_thumbnails::folder([wide, wide * 0.76], sheets, a)
        }
        Some(format) => {
            let sheet = match (sheets.first(), look) {
                (Some(first), _) => Sheet::Page(first),
                (None, None) if c.loader.late(&looking(entry)) => Sheet::Blank(c.loader.mark(40.0)),
                (None, Some(_)) if !entry.away && entry.shows() => Sheet::Broken,
                _ => Sheet::Blank(logo(format, 30.0, a.quiet).opacity(0.6)),
            };
            let count = look.flatten().map_or(1, |look| look.count);
            file_thumbnails::file(room, sheet, count, entry.away, a)
        }
    };
    let about = match entry.format {
        None => row().child(label(inside(look), 12.0, a.quiet).truncate()),
        Some(format) => row()
            .gap(6.0)
            .items_center()
            .child(logo(format, 15.0, a.quiet))
            .child(label(ago(entry.changed), 12.0, a.quiet).shrink().truncate()),
    };
    let kind = match (entry.format, look.flatten()) {
        (None, _) => tr!("import.window.folder_name", name = inside(look)),
        (Some(format), Some(look)) => {
            format!(
                "{}, {}",
                Format::NAMES[format as usize],
                crate::interface::i18n::count(look.count, "count.page", "count.pages")
            )
        }
        (Some(format), None) => Format::NAMES[format as usize].into(),
    };
    let mine = entry.clone();
    let button = pressable(
        format!("import-entry-{at}"),
        format!("{}, {kind}", entry.name),
        a,
        move |c, tx| {
            tell(c, |picker| picker.pick(Some(mine.clone())));
            tx.focus(FILES, false);
        },
    )
    .on_double_press(take)
    .hover_group()
    .role("option")
    .checked(on)
    // The keyboard goes through them with the arrows.
    .focusable(false)
    .size(w, h)
    .radius(PANEL)
    .border(1.0, if on { a.edge() } else { Color::TRANSPARENT })
    .child(
        col()
            .size(w, h)
            .child(el().size(w, h - WORDS).center().pt(6.0).child(picture))
            .child(
                col()
                    .size(w, WORDS)
                    .px(12.0)
                    .pt(6.0)
                    .gap(3.0)
                    .child(
                        text(entry.name.clone())
                            .font(TextStyle::new(13.0, 540.0))
                            .color(if on { a.ink } else { a.readout })
                            .group_color(a.ink)
                            .truncate(),
                    )
                    .child(about),
            ),
    );
    let button = marked(button, on, a);
    // The first of a place are laid out one after another, and those scrolled to are there.
    if picker.shelf.landed.elapsed() > LAID {
        return button;
    }
    button
        .transition(
            Transition::offset(0.0, 16.0)
                .combined(Transition::opacity())
                .paced(SLIDE, HOVER),
        )
        .enter_delay(motion::delay(Set::Feedback, 0.02 * at.min(16) as f32))
}

/// How long ago something was, as people say it.
// shortcut: no dates, as those need the time zone. Add them if weeks and months are too vague.
pub fn ago(then: Option<SystemTime>) -> String {
    let Some(then) = then else {
        return String::new();
    };
    // A file from a clock that is ahead is as new as can be.
    let minutes = then.elapsed().map_or(0, |past| past.as_secs() / 60);
    match minutes {
        0 => tr!("time.now").into(),
        m if m < 60 => crate::interface::i18n::count(m, "time.minute", "time.minutes"),
        m if m < 60 * 24 => crate::interface::i18n::count(m / 60, "time.hour", "time.hours"),
        m if m < 60 * 24 * 14 => crate::interface::i18n::count(m / (60 * 24), "time.day", "time.days"),
        m if m < 60 * 24 * 60 => crate::interface::i18n::count(m / (60 * 24 * 7), "time.week", "time.weeks"),
        m if m < 60 * 24 * 730 => {
            crate::interface::i18n::count(m / (60 * 24 * 30), "time.month", "time.months")
        }
        m => crate::interface::i18n::count(m / (60 * 24 * 365), "time.year", "time.years"),
    }
}

pub fn weight(bytes: u64) -> String {
    let kilo = bytes as f64 / 1024.0;
    match kilo {
        k if k < 1.0 => tr!("import.window.bytes_bytes", bytes = bytes),
        k if k < 1000.0 => tr!("import.window.k_kb", k = format!("{:.0}", k)),
        k if k < 1000.0 * 1024.0 => {
            tr!("import.window.size_mb", size = format!("{:.1}", k / 1024.0))
        }
        k => tr!(
            "import.window.size_gb",
            size = format!("{:.1}", k / 1024.0 / 1024.0)
        ),
    }
}

/// The picked file: its pages, and what comes of bringing it in.
fn details(c: &Canvas, picker: &Picker, [w, h]: [f32; 2], a: &Area) -> El {
    const SIDE: f32 = 20.0;
    let bar = row()
        .size(w, TOOLS)
        .pl(SIDE)
        .pr(10.0)
        .gap(8.0)
        .items_center()
        .child(said(told_of(c, picker, false), a).grow(1.0).shrink())
        .child(done("import-close", a, close));
    let [cancel, main] = buttons(picker, a);
    let foot = row()
        .size(w, FOOT)
        .px(PAD)
        .gap(8.0)
        .items_center()
        .child(cancel)
        .child(main.grow(1.0));
    let left = (h - TOOLS - FOOT).max(0.0);
    let whole = pane(w, h, a).key("import-details").child(bar);
    let panel = col().size(w, left);
    let entry = picker.picked.as_ref();
    let inner = w - 2.0 * SIDE;
    let room = [w - 2.0 * MARGIN, (left * 0.58).floor()];
    let stage = desk(room, a);
    let laid = |stage: El| row().px(MARGIN).child(stage);
    let title = |words: String| {
        text(words)
            .font(TextStyle::new(15.0, 600.0))
            .color(a.ink)
            .w(inner)
            .truncate()
    };
    let fact = |name: &'static str, value: String| {
        row()
            .w(inner)
            .gap(8.0)
            .child(label(name, 12.5, a.quiet).w(74.0))
            .child(label(value, 12.5, a.readout).grow(1.0).shrink().truncate())
    };
    let Some(entry) = entry else {
        let nothing = panel
            .items_center()
            .justify_center()
            .px(24.0)
            .gap(6.0)
            .child(file_thumbnails::samples(a).mb(16.0))
            .child(
                text(tr!("import.window.pick_a_file_to_look_inside"))
                    .font(TextStyle::new(15.0, 600.0))
                    .color(a.ink)
                    .align(Align::Center)
                    .wrap(),
            )
            .child(
                label(
                    tr!("import.window.press_it_twice_to_bring_it_right"),
                    13.5,
                    a.quiet,
                )
                .align(Align::Center)
                .wrap(),
            );
        return whole.child(nothing).child(foot);
    };
    let look = picker.shelf.look(entry, side());
    let Some(format) = entry.format else {
        let sheets = look.flatten().map_or(&[][..], |look| &look.sheets);
        let thing = file_thumbnails::folder([190.0, 144.0], sheets, a);
        let look = look.flatten();
        let holds = look.map(|look| {
            let files = crate::interface::i18n::count(look.count, "count.file", "count.files");
            match look.folders {
                0 => files,
                folders => format!(
                    "{files}, {}",
                    crate::interface::i18n::count(folders, "count.folder", "count.folders")
                ),
            }
        });
        let about = col()
            .px(SIDE)
            .pt(PAD)
            .gap(7.0)
            .child(title(entry.name.clone()))
            .children(holds.map(|words| fact(tr!("import.window.holds"), words)))
            .child(fact(tr!("settings.art.changed"), ago(entry.changed)));
        let panel = panel.child(laid(stage.center().child(thing))).child(about);
        return whole.child(panel).child(foot);
    };
    let sheets = picker.preview.as_ref().map_or(&[][..], |p| &p.sheets);
    let sheet = sheets.get(picker.at);
    let refused = picker.refused();
    let count = sheets.len();
    // Until the pages are here, the small picture stands in for the first.
    let known = look.flatten().and_then(|look| look.sheets.first());
    let size = sheet.map(|info| info.size).or(known.map(|known| known.1));
    let wait = c.loader.wait(&picker.opening());
    let mut there = Vec::new();
    if let Some(size) = size {
        let fits = [0, 1].map(|i| f64::from(room[i] - 2.0 * 20.0).max(1.0) / size[i].max(1.0));
        let scale = fits[0].min(fits[1]);
        let shown = size.map(|v| ((v * scale) as f32).max(1.0));
        let shot = sheet
            .zip(picker.preview.as_ref())
            .and_then(|(info, preview)| {
                preview.shot(Want {
                    spot: info.spot,
                    size: shown.map(|v| ((v * art::dense()).round() as u32).max(1)),
                    part: None,
                })
            });
        let image = match (&shot, known) {
            (Some(shot), _) => Some(&shot.image),
            (None, Some((image, _))) if picker.at == 0 => Some(image),
            _ => None,
        };
        let picture = image.map(|image| {
            el().absolute(0.0, 0.0)
                .size(shown[0], shown[1])
                .pixels(image.pixels())
        });
        let at = [0, 1].map(|i| (room[i] - shown[i]) / 2.0);
        // More pages lie under the open one, as many as are left up to two.
        let left = count.saturating_sub(picker.at + 1).min(2);
        there.extend(
            (0..left)
                .rev()
                .map(|i| file_thumbnails::under(i, shown, a).absolute(at[0], at[1])),
        );
        there.push(
            el().key(format!(
                "import-sheet-{}-{}",
                entry.path.display(),
                picker.at
            ))
            .absolute(at[0], at[1])
            .size(shown[0], shown[1])
            .instant_changes()
            .transition(
                Transition::offset(24.0 * picker.dir, 0.0)
                    .combined(Transition::opacity())
                    .paced(SLIDE, HOVER),
            )
            .child(paper(shown, picture, a)),
        );
    }
    let middle =
        |thing: El, size: f32| thing.absolute((room[0] - size) / 2.0, (room[1] - size) / 2.0);
    match (size, refused) {
        (None, Some(_)) => {
            let sheet = el().size(132.0, 132.0).center();
            there.push(middle(sheet.child(file_thumbnails::broken(132.0, a)), 132.0));
        }
        (None, None) if wait > Wait::Short => there.push(middle(c.loader.mark(84.0), 84.0)),
        (None, None) => there.push(middle(logo(format, 48.0, a.quiet).opacity(0.5), 48.0)),
        (Some(_), _) if wait > Wait::Short => there.push(
            el().key("import-loading")
                .absolute((room[0] - 48.0) / 2.0, room[1] - 60.0)
                .size(48.0, 48.0)
                .center()
                .radius(PANEL)
                .fill(a.deep)
                .border(1.0, a.line())
                .transition(Transition::opacity().paced(HOVER, HOVER))
                .child(c.loader.mark(34.0)),
        ),
        _ => {}
    }
    let stage = stage
        .role("img")
        .label(match sheet {
            Some(info) => info.name.clone(),
            None => entry.name.clone(),
        })
        .children(there);
    let step = |key, name, icon, by: isize, end: bool| {
        let button = icon_button(key, name, icon, [32.0, 16.0], a, move |c, _| {
            tell(c, |picker| picker.flip(by));
        });
        off(button, end)
    };
    let flip = row()
        .w(inner)
        .h(44.0)
        .items_center()
        .child(step(
            "import-back",
            tr!("sidebar.previous_page"),
            LEFT,
            -1,
            picker.at == 0,
        ))
        .child(
            label(
                match sheet {
                    Some(info) => tr!(
                        "import.window.current_of_count_total",
                        current = picker.at + 1,
                        count = count,
                        total = info.name
                    ),
                    None => String::new(),
                },
                12.5,
                a.readout,
            )
            .grow(1.0)
            .shrink()
            .align(Align::Center)
            .truncate(),
        )
        .child(step(
            "import-next",
            tr!("sidebar.next_page"),
            RIGHT,
            1,
            picker.at + 1 >= count,
        ));
    let kind = Format::NAMES[format as usize];
    let mut lines = vec![
        title(entry.name.clone()),
        fact(
            tr!("tools.kind"),
            format!("{kind}, {}", weight(entry.bytes)),
        ),
        fact(tr!("settings.art.changed"), ago(entry.changed)),
    ];
    lines.extend(sheet.map(|info| {
        fact(
            tr!("import.window.page_size"),
            told(info.size, c.presets.unit()),
        )
    }));
    let say = |words: String, color| label(words, 12.5, color).w(inner).wrap();
    // Until all of it is here and drawn, how far that is.
    let busy = wait > Wait::Short && refused.is_none();
    lines.extend(busy.then(|| c.loader.progress(&picker.opening(), inner, a).mt(6.0)));
    let status = match (refused, &picker.brought) {
        (Some(why), _) => say(why.to_owned(), a.warning),
        _ if entry.away => say(
            tr!("import.window.this_file_is_in_the_cloud_importing").into(),
            a.quiet,
        ),
        (None, None) if busy => say(
            tr!("import.window.you_can_import_it_already_it_goes").into(),
            a.quiet,
        ),
        (None, None) => say(tr!("import.window.opening").into(), a.quiet),
        (None, Some(_)) => say(
            match (format, count) {
                (Format::Mugen, _) if c.has_content() => {
                    tr!("import.window.takes_the_place_of_the_open_board")
                }
                (Format::Mugen, _) => tr!("import.window.opens_as_the_board"),
                _ => tr!("import.window.comes_after_the_pages_of_this_board"),
            }
            .into(),
            a.readout,
        ),
    };
    lines.push(
        status
            .mt(6.0)
            .role("status")
            .live_region(LiveRegion::Polite),
    );
    if let Some((_, notes)) = &picker.brought {
        lines.extend(notes.iter().map(|line| say(line.clone(), a.quiet)));
    }
    let about = col()
        .key("import-about")
        .w(w)
        .grow(1.0)
        .min_h(0.0)
        .px(SIDE)
        .pb(PAD)
        .gap(7.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(16.0)
        .children((count > 1).then_some(flip))
        .children((count <= 1).then(|| el().h(8.0)))
        .children(lines);
    let panel = panel.child(laid(stage)).child(about);
    whole.child(panel).child(foot)
}

/// What there is here, or what is `picked` where there is no room for its pages, in one line and a
/// quieter one.
fn told_of(c: &Canvas, picker: &Picker, picked: bool) -> [String; 2] {
    let files = picker.shown.iter().filter(|e| e.format.is_some()).count();
    let folders = picker.shown.len() - files;
    let full = matches!(&picker.shelf.list, Some(Ok(all)) if all.len() >= MOST);
    match (
        picker.picked.as_ref().filter(|_| picked),
        &picker.shelf.list,
    ) {
        (Some(entry), _) => {
            let about = entry
                .format
                .map_or(tr!("import.window.folder").into(), |format| {
                    format!(
                        "{}, {}",
                        Format::NAMES[format as usize],
                        weight(entry.bytes)
                    )
                });
            let why = picker.refused().map(str::to_owned);
            let opening = picker.opening();
            let late = c.loader.late(&opening);
            let now = waits(c).into_iter().find(|w| late && w.0 == opening);
            let now = now.map(|(_, now)| now.words());
            [entry.name.clone(), why.or(now).unwrap_or(about)]
        }
        (None, None) => [tr!("import.window.looking_for_files").into(), String::new()],
        (None, Some(Err(_))) => [
            tr!("import.window.this_folder_cannot_be_opened").into(),
            String::new(),
        ],
        (None, Some(Ok(_))) => {
            let words = match (files, folders) {
                (0, 0) => tr!("import.window.no_files").into(),
                (0, _) => crate::interface::i18n::count(folders, "count.folder", "count.folders"),
                (_, 0) => crate::interface::i18n::count(files, "count.file", "count.files"),
                _ => tr!(
                    "import.window.name_and_current",
                    name = crate::interface::i18n::count(files, "count.file", "count.files"),
                    current = crate::interface::i18n::count(folders, "count.folder", "count.folders")
                ),
            };
            let more = match (full, files) {
                (true, _) => tr!("import.window.there_are_more_use_the_system_window"),
                (_, 0) => "",
                // The pages beside the files say so.
                _ if !picked => "",
                _ => tr!("import.window.pick_one_to_bring_it_in"),
            };
            [words, more.into()]
        }
    }
}

/// What a window is about to do, in one line and a quieter one.
pub fn said([first, second]: [String; 2], a: &Area) -> El {
    col()
        .gap(2.0)
        .role("status")
        .live_region(LiveRegion::Polite)
        .child(
            text(first)
                .font(TextStyle::new(13.5, 500.0))
                .color(a.ink)
                .truncate(),
        )
        .children((!second.is_empty()).then(|| label(second, 12.0, a.quiet).truncate()))
}

/// The way out, and the one that says what it will do as soon as that is known.
fn buttons(picker: &Picker, a: &Area) -> [El; 2] {
    let picked = picker.picked.as_ref();
    let words = match (picked.map(|entry| entry.format), &picker.brought) {
        (Some(None), _) => tr!("file.open").into(),
        (Some(Some(Format::Mugen)), _) => tr!("import.window.open_board").into(),
        (Some(_), Some((pages, _))) => tr!(
            "import.window.add_name",
            name = crate::interface::i18n::count(*pages, "count.page", "count.pages")
        ),
        _ => tr!("file.import").into(),
    };
    let main = main_button(GO, words, a, take);
    [
        soft("import-cancel", tr!("common.cancel"), a, close),
        off(main, picked.is_none() || picker.refused().is_some()),
    ]
}
