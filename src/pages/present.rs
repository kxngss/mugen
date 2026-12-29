//! Presenting a board: its pages one after the other as slides, over the whole screen. The slides
//! are the board itself without its controls. With a second screen, whoever presents has the notes,
//! the next slide and the time there. The notes are written on a card over the board.

use crate::app::features;
use crate::app::features::owners::Owned;
use crate::canvas::{Canvas, Page, Views, WINDOW};
use crate::interface::icons::line_icon;
use crate::interface::menu_parts::button;
use crate::interface::motion::{Paced, SETTLE, SETTLED};
use crate::interface::panel_controls::{
    CHECK, CHEVRON, CLOSE, hairline, icon_button, off, pressable,
};
use crate::interface::pointers::dress;
use crate::interface::{icons, layout, surfaces};
use crate::object::frame::View;
use crate::object::graph::plot;
use crate::pages::overview;
use crate::tools::{Tool, laser};
use rune::{
    CloseResponse, Color, Cursor, Cx, Display, Drag, El, Key, KeyEvent, MagnifyEvent, Phase,
    PointerEvent, ScrollSpec, SharedWindowSpec, TextEdit, TextStyle, Transition, Tx, WheelEvent,
    WindowPlacement, col, el, memo, row, text, text_input,
};
use std::f32::consts::FRAC_PI_2;
use std::time::{Duration, Instant};

/// The longest notes a page may have, in letters.
const MOST_NOTES: usize = 20_000;

/// What a page has for presenting it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Talk {
    /// What whoever presents it wants to say, which only they see then.
    pub notes: String,
    /// Whether the presentation goes past it.
    pub left_out: bool,
}

crate::file::stored!(Talk { notes, left_out } or Self::default());

impl Talk {
    /// Without what notes cannot hold.
    pub fn tidy(mut self) -> Self {
        let plain = |c: &char| !c.is_control() || matches!(c, '\n' | '\t');
        self.notes = self.notes.chars().filter(plain).take(MOST_NOTES).collect();
        self
    }
}

/// A board with a frame.
pub const ICON: [&str; 3] = ["M3 4h18v12H3z", "M12 16v4M8 20h8", "M10 7.5l4.5 2.5-4.5 2.5z"];
/// A sheet with lines.
pub const NOTES: [&str; 2] = ["M5 4h14v16H5z", "M8.5 9h7M8.5 12.5h7M8.5 16h4"];
/// An eye that is shut.
pub const SKIPPED: [&str; 2] = [
    "M3 3l18 18",
    "M10 5.3A9.5 9.5 0 0 1 21.5 12a12 12 0 0 1-2.3 3.3M6.2 7A12 12 0 0 0 2.5 12a9.8 9.8 0 0 0 13.6 5.6",
];
const SWAP: [&str; 2] = ["M7 4 3 8l4 4M3 8h14", "M17 12l4 4-4 4M21 16H7"];
/// Named so that the keys typed in it stay its own.
const FIELD: &str = "type-notes";
const CARD: [f32; 2] = [340.0, 240.0];
/// Points a press may move and still be a click.
const STILL: f32 = 4.0;
/// The key of the second window.
const FAR: &str = "presenter";

/// The presentation under way, and the notes being written.
#[derive(Default)]
pub struct Stage {
    pub show: Option<Show>,
    noting: Option<Noting>,
    /// Whether the window was put over the whole screen, and the screen kept on.
    full: bool,
    awake: bool,
}

impl Stage {
    /// Whether notes are being written.
    pub fn is_noting(&self) -> bool {
        self.noting.is_some()
    }
}

/// A presentation.
pub struct Show {
    /// Whether the slides are in Mugen's own window. Otherwise they are in the second one, and the
    /// notes in this.
    pub here: bool,
    /// Whether the second window was put over the whole screen.
    far: bool,
    begun: Instant,
    /// The seconds the clock shows.
    told: u64,
    /// The window the slides are laid out for.
    size: (f32, f32),
    /// Whether the laser is drawing, so letting go is no click.
    drawing: bool,
    /// What is as it was afterwards.
    views: Views,
    tool: Tool,
}

/// The notes of a page being written.
struct Noting {
    page: usize,
    edit: TextEdit,
    /// What they were before.
    from: String,
}

/// The slide `by` pages on from `at`, past those that are left out.
fn beside(left_out: &[bool], at: usize, by: isize) -> Option<usize> {
    let mut at = at;
    loop {
        at = at.checked_add_signed(by)?;
        if !*left_out.get(at)? {
            return Some(at);
        }
    }
}

/// The slide to begin with: `at`, or the nearest after it, or else before it.
fn opening(left_out: &[bool], at: usize) -> Option<usize> {
    if left_out.get(at) == Some(&false) {
        return Some(at);
    }
    beside(left_out, at, 1).or_else(|| beside(left_out, at, -1))
}

fn left_out(c: &Canvas) -> Vec<bool> {
    c.pages().iter().map(|page| page.talk.left_out).collect()
}

fn active(c: &Canvas) -> usize {
    let id = c.active_page_id();
    c.pages().iter().position(|page| page.id == id).unwrap_or(0)
}

/// Where a page is as a slide: all of its sheet, or of what is on it, in a window of this size.
pub fn framed(page: &Page, (w, h): (f32, f32)) -> View {
    overview::whole(page, [w, h], 0.0, w)
}

/// The screens to present on: whether the slides go on the one Mugen is on, and the other one.
/// The audience is taken to look at the screen that is not the main one.
fn screens() -> Option<(bool, Display)> {
    // Without knowing where the window is, the notes could end up in front of the audience.
    let (place, _) = WINDOW.get()?.placement()?.display?;
    let all = rune::displays();
    let main = all.iter().find(|screen| screen.position == place)?.primary;
    let others = all.into_iter().filter(|screen| screen.position != place);
    others.max_by_key(|screen| screen.primary).map(|other| (!main, other))
}

pub fn from_first(c: &mut Canvas, tx: &mut Tx) {
    start(c, 0, tx);
}

pub fn from_here(c: &mut Canvas, tx: &mut Tx) {
    start(c, active(c), tx);
}

fn start(c: &mut Canvas, at: usize, tx: &mut Tx) {
    let Some(at) = opening(&left_out(c), at) else {
        return c.say(tr!("present.every_page_is_left_out"));
    };
    if c.settings.is_some() {
        crate::pages::page_settings::close(c, tx);
    }
    if c.stock.is_open() {
        crate::tools::components::shut(c, tx);
    }
    keep(c);
    c.put_down();
    c.overview = false;
    c.selection.clear();
    tx.blur();
    let tool = c.picked();
    if tool != Tool::Laser {
        c.set_tool(Tool::Select);
    }
    // The other screen is for the notes. The board in the settings has none.
    let two = c.guest.is_none() && features::places::has("notes-card");
    let screens = two.then(screens).flatten();
    let views = c.set_stage();
    c.stage.show = Some(Show {
        here: screens.as_ref().is_none_or(|(here, _)| *here),
        far: false,
        begun: Instant::now(),
        told: 0,
        size: (0.0, 0.0),
        drawing: false,
        views,
        tool,
    });
    lay(c);
    c.show_page(c.pages()[at].id);
    if let Some((here, screen)) = screens {
        let ((x, y), (w, h)) = (screen.position, screen.size);
        let place = WindowPlacement {
            position: (x + w as i32 / 8, y + h as i32 / 8),
            content_size: (w * 3 / 4, h * 3 / 4),
            scale: screen.scale,
            full_screen: !here,
            ..WindowPlacement::default()
        };
        let far = SharedWindowSpec::new(FAR, tr!("present.presenter_view"), (960.0, 600.0), far_view)
            .window_placement(place)
            .poll(far_step)
            .on_key_capture(press)
            .on_open_failed(|c: &mut Canvas, _, _| {
                if let Some(show) = &mut c.stage.show {
                    show.here = true;
                }
            })
            .on_close_request(|c: &mut Canvas, _| {
                // Without its slides there is no presentation. Without its notes there is.
                if c.stage.show.as_ref().is_some_and(|show| !show.here) {
                    finish(c);
                }
                CloseResponse::Close
            });
        tx.open_shared_window(far);
    }
}

/// Lays the slides out for the window they are in.
fn lay(c: &mut Canvas) {
    let size = c.viewport();
    let Some(show) = &mut c.stage.show else {
        return;
    };
    if std::mem::replace(&mut show.size, size) != size {
        (0..c.pages().len()).for_each(|at| c.frame_slide(at));
    }
}

/// Ends the presentation. The windows follow in their next frame.
pub fn finish(c: &mut Canvas) {
    if let Some(show) = c.stage.show.take() {
        c.leave_stage(show.views);
        c.set_tool(show.tool);
        c.hover = None;
    }
}

fn go(c: &mut Canvas, by: isize) {
    if let Some(to) = beside(&left_out(c), active(c), by) {
        go_to(c, to);
    }
}

fn go_to(c: &mut Canvas, to: usize) {
    // Somebody else may have changed it in the meantime.
    c.frame_slide(to);
    c.select_page(c.pages()[to].id);
}

fn swap(c: &mut Canvas) {
    if let Some(show) = &mut c.stage.show {
        show.here = !show.here;
    }
}

fn point(c: &mut Canvas) {
    if !Tool::Laser.allowed() {
        return;
    }
    let laser = c.picked() == Tool::Laser;
    c.set_tool(if laser { Tool::Select } else { Tool::Laser });
}

/// The keys while presenting, in both windows. None reaches the board.
pub fn press(c: &mut Canvas, ev: &KeyEvent, _: &mut Tx) -> bool {
    if c.stage.show.is_none() {
        return false;
    }
    let left_out = left_out(c);
    match &ev.key {
        Key::Escape => finish(c),
        Key::Right | Key::Down | Key::PageDown | Key::Enter => go(c, 1),
        Key::Left | Key::Up | Key::PageUp | Key::Backspace => go(c, -1),
        Key::Text(typed) if typed == " " => go(c, if ev.mods.shift { -1 } else { 1 }),
        Key::Text(typed) if typed.eq_ignore_ascii_case("l") => point(c),
        Key::Home => go_to(c, opening(&left_out, 0).unwrap_or(0)),
        Key::End => go_to(c, opening(&left_out, left_out.len() - 1).unwrap_or(0)),
        _ => {}
    }
    true
}

/// Moves the clock on once a second, in the window that has it.
fn tick(show: &mut Show, tx: &mut Tx) -> bool {
    let past = show.begun.elapsed();
    let left = 1.0 - past.as_secs_f64().fract();
    tx.wake_after(Duration::from_secs_f64(left.max(0.01)));
    std::mem::replace(&mut show.told, past.as_secs()) != past.as_secs()
}

/// Each frame of Mugen's window: it covers the screen while it has the slides.
pub fn step(c: &mut Canvas, tx: &mut Tx) -> bool {
    let noted = follow(c);
    let stage = &mut c.stage;
    let here = stage.show.as_ref().is_some_and(|show| show.here);
    if stage.full != here {
        // shortcut: a window that covered the screen before does not afterwards. Ask the view for
        // `is_full_screen` first if people work like that.
        tx.set_full_screen(here);
        stage.full = here;
    }
    if stage.awake != stage.show.is_some() {
        stage.awake = !stage.awake;
        tx.set_keep_awake(stage.awake);
    }
    let Some(show) = &mut stage.show else {
        return noted;
    };
    let ticked = !show.here && tick(show, tx);
    noted || ticked
}

/// The same of the second window, which goes with the presentation.
fn far_step(c: &mut Canvas, _: f64, tx: &mut Tx) -> bool {
    let Some(show) = &mut c.stage.show else {
        tx.close_window();
        return false;
    };
    let full = !show.here;
    if show.far != full {
        tx.set_full_screen(full);
        show.far = full;
    }
    let ticked = tick(show, tx);
    if ticked && rune::displays().len() < 2 {
        // Its screen is gone, and what was on it must not cover the slides.
        show.here = true;
        tx.close_window();
    }
    ticked
}

fn far_view(c: &Canvas, cx: &mut Cx<Canvas>) -> El {
    match &c.stage.show {
        Some(show) if show.here => desk(c, cx.window_size()),
        Some(_) => crate::canvas::window_view::window(c, cx),
        None => el(),
    }
}

/// The page as a slide: only the board, and over it what takes the clicks.
pub fn slide(c: &Canvas, back: Color, board: El) -> El {
    let hidden = c.tool() == Tool::Laser && c.hover.is_some();
    let over = el()
        .key("slide")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .hit()
        .role("button")
        .label(tr!("present.next_slide"))
        .cursor(if hidden { Cursor::Hidden } else { dress(Cursor::Default) })
        .on_pointer_move_local(|c: &mut Canvas, ev: PointerEvent, _: &mut Tx| {
            c.hover = Some([ev.x, ev.y]);
        })
        .on_hover_change(|c: &mut Canvas, inside, _: &mut Tx| {
            if !inside {
                c.hover = None;
            }
        })
        .on_wheel(|_: &mut Canvas, _: WheelEvent, _: &mut Tx| true)
        .on_magnify(|_: &mut Canvas, _: MagnifyEvent, _: &mut Tx| true)
        .on_drag(click);
    el().key("root")
        .w_full()
        .h_full()
        .fill(back)
        .on_layout_tx(|c: &mut Canvas, _, _: &mut Tx| lay(c))
        .child(board)
        .child(over)
}

/// A click goes on. With the laser, a drag draws.
fn click(c: &mut Canvas, d: &mut Drag, tx: &mut Tx) {
    let laser = c.tool() == Tool::Laser;
    let still = d.dx.hypot(d.dy) <= STILL;
    let Some(show) = &mut c.stage.show else {
        return;
    };
    let was = show.drawing;
    match d.phase {
        Phase::Down => show.drawing = false,
        Phase::Move if laser && (was || !still) => {
            show.drawing = true;
            c.hover = Some([d.x, d.y]);
            if !was {
                d.phase = Phase::Down;
                laser::drag(c, d, tx);
                d.phase = Phase::Move;
            }
            laser::drag(c, d, tx);
        }
        Phase::Move => {}
        Phase::Up if was => {
            show.drawing = false;
            laser::drag(c, d, tx);
        }
        Phase::Up if still && !d.cancelled() => go(c, 1),
        Phase::Up => {}
    }
}

/// A page as the audience sees it, as large as there is room for.
fn small(c: &Canvas, at: usize, role: &str, [w, h]: [f32; 2]) -> El {
    let page = &c.pages()[at];
    let whole = c.viewport();
    let scale = (w / whole.0.max(1.0)).min(h / whole.1.max(1.0));
    let size = [whole.0 * scale, whole.1 * scale];
    let look = (
        [page.version, plot::made()],
        size.map(f32::to_bits),
        [whole.0.to_bits(), whole.1.to_bits()],
    );
    let picture = memo(format!("present-{role}-{}", page.id), look, || {
        let (view, by) = (framed(page, whole), f64::from(scale));
        let view = View {
            origin: view.origin.map(|v| v * by),
            zoom: view.zoom * by,
            size: size.map(f64::from),
        };
        overview::drawn(page, &view, false, c.theme()).clip_rounded(6.0)
    });
    el().size(size[0], size[1])
        .border(1.0, hairline(c.theme()))
        .radius(6.0)
        .child(picture)
}

fn clock(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match hours {
        0 => format!("{minutes:02}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

/// What whoever presents sees: the slide, the next one, the notes and the time.
pub fn desk(c: &Canvas, (w, h): (f32, f32)) -> El {
    const PAD: f32 = 20.0;
    const HEAD: f32 = 64.0;
    const FOOT: f32 = 60.0;
    let t = c.theme();
    let left_out = left_out(c);
    let at = active(c);
    let count = left_out.iter().filter(|out| !**out).count();
    let nth = left_out[..=at].iter().filter(|out| !**out).count();
    let told = c.stage.show.as_ref().map_or(0, |show| show.told);
    let words = |words: String, size: f32, color: Color| {
        text(words)
            .font(TextStyle::new(size, 480.0).features("'tnum' 1"))
            .color(color)
    };
    let laser = c.picked() == Tool::Laser;
    let act = |key: &'static str, name: &'static str, icon, does: fn(&mut Canvas)| {
        icon_button(key, name, icon, 38.0, t, move |c, _| does(c)).border(1.0, hairline(t))
    };
    let head = row()
        .size(w, HEAD)
        .px(PAD)
        .gap(8.0)
        .items_center()
        .window_drag_thresholded()
        .child(words(clock(told), 28.0, t.ink).key("present-clock"))
        .child(
            words(tr!("present.slide_at_of_count", at = nth, count = count), 14.0, t.quiet)
                .pl(12.0)
                .grow(1.0),
        )
        .children(Tool::Laser.allowed().then(|| {
            act("present-laser", tr!("tools.laser.laser"), icons::tool(Tool::Laser), point)
                .checked(laser)
                .fill(if laser { t.selected.alpha(0.55) } else { Color::TRANSPARENT })
        }))
        .child(act("present-swap", tr!("present.swap_screens"), &SWAP, swap))
        .child(act("present-end", tr!("present.end"), CLOSE, finish).help_keys(["Esc"]));
    let room = (h - HEAD - FOOT - PAD).max(0.0);
    let left = ((w - 3.0 * PAD) * 0.6).max(0.0);
    let right = (w - 3.0 * PAD - left).max(0.0);
    let scale = {
        let whole = c.viewport();
        (left / whole.0.max(1.0)).min(room / whole.1.max(1.0)).max(1e-3)
    };
    // The pointer over the picture is the laser on the slide.
    let now = small(c, at, "now", [left, room])
        .hit()
        .cursor(dress(Cursor::Default))
        .on_pointer_move_local(move |c: &mut Canvas, ev: PointerEvent, _: &mut Tx| {
            c.hover = Some([ev.x / scale, ev.y / scale]);
        })
        .on_hover_change(|c: &mut Canvas, inside, _: &mut Tx| {
            if !inside {
                c.hover = None;
            }
        });
    let next = beside(&left_out, at, 1);
    let shown = match next {
        Some(next) => small(c, next, "next", [right, room * 0.4]),
        None => words(tr!("present.this_is_the_last_slide").into(), 14.0, t.quiet),
    };
    let notes = &c.pages()[at].talk.notes;
    let notes = match notes.trim().is_empty() {
        true => words(tr!("present.no_notes_for_this_page").into(), 14.0, t.quiet),
        false => words(notes.clone(), 18.0, t.ink),
    };
    let notes = col()
        // Those of another page begin at their top.
        .key(format!("present-notes-{}", c.pages()[at].id))
        .w(right)
        .grow(1.0)
        .shrink()
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(notes.w(right));
    let beside_it = col()
        .size(right, room)
        .gap(10.0)
        .child(words(tr!("present.next_slide").into(), 13.0, t.quiet))
        .child(shown)
        .child(words(tr!("settings.keys.presenter_notes").into(), 13.0, t.quiet).pt(8.0))
        .child(notes);
    let turn = |key: &'static str, name: &'static str, angle: f32, by: isize, any: bool| {
        let button = pressable(key, name, t, move |c, _| go(c, by))
            .size(56.0, 40.0)
            .center()
            .help(name)
            .border(1.0, hairline(t))
            .child(line_icon(CHEVRON, 18.0, t.icon).rotate(angle));
        off(button, !any)
    };
    let foot = row()
        .size(w, FOOT)
        .px(PAD)
        .gap(8.0)
        .items_center()
        .child(turn(
            "present-back",
            tr!("present.previous_slide"),
            FRAC_PI_2,
            -1,
            beside(&left_out, at, -1).is_some(),
        ))
        .child(turn(
            "present-on",
            tr!("present.next_slide"),
            -FRAC_PI_2,
            1,
            next.is_some(),
        ));
    col()
        .key("desk")
        .size(w, h)
        .fill(t.surface)
        .child(head)
        .child(
            row()
                .size(w, room)
                .px(PAD)
                .gap(PAD)
                .items_start()
                .child(col().size(left, room).child(now))
                .child(beside_it),
        )
        .child(foot)
}

/// Leaves a page out of the presentation, or takes it in again.
pub fn leave_out(c: &mut Canvas, id: usize) {
    keep(c);
    if let Some(page) = c.pages().iter().find(|page| page.id == id) {
        let talk = Talk {
            left_out: !page.talk.left_out,
            ..page.talk.clone()
        };
        c.talk_page(id, talk);
    }
}

/// Opens the notes of the open page, or closes them.
pub fn notes(c: &mut Canvas, tx: &mut Tx) {
    if c.stage.noting.is_some() {
        shut(c, tx);
    } else {
        write(c, tx);
    }
}

/// Opens them, or goes on in them.
pub fn write(c: &mut Canvas, tx: &mut Tx) {
    keep(c);
    c.finish_work();
    c.stage.noting = Some(noting(c));
    tx.focus_when_shown(FIELD, false);
}

pub fn shut(c: &mut Canvas, tx: &mut Tx) {
    keep(c);
    c.stage.noting = None;
    tx.blur();
}

fn noting(c: &Canvas) -> Noting {
    let page = c.page();
    Noting {
        page: page.id,
        edit: TextEdit::new(page.talk.notes.clone()),
        from: page.talk.notes.clone(),
    }
}

/// Takes the notes being typed over to their page.
pub fn keep(c: &mut Canvas) {
    let Some(noting) = &c.stage.noting else {
        return;
    };
    let (id, typed) = (noting.page, noting.edit.text.to_owned());
    if *typed == noting.from {
        return;
    }
    let Some(page) = c.pages().iter().find(|page| page.id == id) else {
        return;
    };
    let talk = Talk {
        notes: typed,
        ..page.talk.clone()
    };
    let talk = talk.tidy();
    c.talk_page(id, talk.clone());
    if let Some(noting) = &mut c.stage.noting {
        noting.from = talk.notes;
    }
}

/// Has the card go along to another page, and to what others or undoing make of the notes.
fn follow(c: &mut Canvas) -> bool {
    let Some(open) = &c.stage.noting else {
        return false;
    };
    let page = c.page();
    let other = open.page != page.id;
    let changed = open.from != page.talk.notes && open.edit.text.as_str() == open.from;
    if other {
        keep(c);
    }
    if other || changed {
        c.stage.noting = Some(noting(c));
    }
    other || changed
}

/// The card the notes are written on.
pub fn card(c: &Canvas, viewport: (f32, f32)) -> Option<El> {
    let noting = c.stage.noting.as_ref()?;
    let t = c.theme();
    let page = c.page();
    let [w, h] = CARD;
    let want = [viewport.0 - w - 20.0, viewport.1 - h - 20.0, w, h];
    let [x, y] = layout::clear(c, want, 12.0, viewport);
    let head = row()
        .size(w, 42.0)
        .pl(14.0)
        .pr(6.0)
        .items_center()
        .child(
            text(tr!("settings.keys.presenter_notes"))
                .font(TextStyle::new(13.5, 560.0))
                .color(t.ink)
                .grow(1.0),
        )
        .child(
            button("notes-close", tr!("present.close_notes"), t, shut)
                .size(30.0, 30.0)
                .child(line_icon(CLOSE, 14.0, t.icon)),
        );
    let field = text_input(&noting.edit, TextStyle::new(13.5, 460.0))
        .key(FIELD)
        .label(tr!("settings.keys.presenter_notes"))
        .placeholder(tr!("present.only_you_see_these_while_presenting"), t.quiet)
        .size(w - 20.0, h - 42.0 - 44.0)
        .padding(9.0)
        .radius(9.0)
        .color(t.ink)
        .fill(t.canvas)
        .border(1.0, hairline(t))
        .on_edit_opt(|c: &mut Canvas| c.stage.noting.as_mut().map(|noting| &mut noting.edit))
        .on_focus_change(|c: &mut Canvas, focused, _: &mut Tx| {
            if !focused {
                keep(c);
            }
        })
        .on_key_preview(|_: &mut Canvas, key: &KeyEvent, tx: &mut Tx| {
            let done = key.key == Key::Escape;
            if done {
                tx.blur();
            }
            done
        });
    let (id, out) = (page.id, page.talk.left_out);
    let words = tr!("settings.keys.leave_out_of_the_presentation");
    let skip = pressable("notes-leave-out", words, t, move |c, _| leave_out(c, id))
        .role("checkbox")
        .checked(out)
        .h(32.0)
        .px(8.0)
        .gap(8.0)
        .radius(8.0)
        .child(
            row()
                .size(16.0, 16.0)
                .center()
                .radius(4.0)
                .border(1.0, t.icon)
                .children(out.then(|| line_icon(CHECK, 12.0, t.ink))),
        )
        .child(text(words).font(TextStyle::new(12.5, 480.0)).color(t.ink));
    Some(
        surfaces::card("notes-card", CARD, 16.0, t)
            .absolute(x, y)
            .role("dialog")
            .label(tr!("settings.keys.presenter_notes"))
            .hit()
            .cursor(dress(Cursor::Default))
            .transition(Transition::opacity().paced(SETTLE, SETTLED))
            .child(
                col()
                    .size(w, h)
                    .child(head)
                    .child(col().px(10.0).child(field))
                    .child(row().px(6.0).h(44.0).items_center().child(skip)),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn slides_go_past_what_is_left_out() {
        let out = [true, false, true, false, true];
        assert_eq!(opening(&out, 0), Some(1));
        assert_eq!(opening(&out, 2), Some(3));
        assert_eq!(opening(&out, 4), Some(3), "nothing comes after it");
        assert_eq!(beside(&out, 1, 1), Some(3));
        assert_eq!(beside(&out, 3, 1), None);
        assert_eq!(beside(&out, 3, -1), Some(1));
        assert_eq!(opening(&[true, true], 0), None);
    }

    #[test]
    fn a_presentation_leaves_the_views_as_they_were() {
        let mut app = Runtime::new(
            Canvas::default(),
            crate::canvas::window_view::view,
            (1200.0, 800.0),
            Env::new(true, 1.0),
        );
        app.poll = Some(crate::canvas::frame_loop::poll);
        app.hooks.on_key_capture = Some(crate::commands::shortcuts::press);
        app.update(|c, _| {
            c.add_page();
            c.add_page();
            c.select_page(1);
            c.set_tool(Tool::Pencil);
        });
        (0..40).for_each(|_| {
            app.frame(0.05);
        });
        let middle = app.state.pages()[1].id;
        app.update(|c, _| leave_out(c, middle));
        let views = |c: &Canvas| -> Vec<_> {
            c.pages().iter().map(|page| (page.origin, page.zoom)).collect()
        };
        let (before, edits) = (views(&app.state), app.state.stamp());
        app.update(from_first);
        (0..40).for_each(|_| {
            app.frame(0.05);
        });
        assert!(app.presented("toolbar-surface").is_none(), "nothing but the slide shows");
        app.key(KeyEvent {
            key: Key::PageDown,
            mods: rune::Mods::NONE,
        });
        app.frame(0.05);
        assert_eq!(active(&app.state), 2);
        app.key(KeyEvent {
            key: Key::Escape,
            mods: rune::Mods::NONE,
        });
        app.frame(0.05);
        assert!(app.state.stage.show.is_none());
        assert_eq!(views(&app.state), before);
        assert_eq!(app.state.picked(), Tool::Pencil);
        assert_eq!(app.state.stamp(), edits, "presenting is no edit");
    }

    #[test]
    fn notes_are_kept_once_and_can_be_undone() {
        let mut c = Canvas::default();
        c.stage.noting = Some(noting(&c));
        c.stage.noting.as_mut().unwrap().edit = TextEdit::new("Say\u{7} hello\n".to_owned());
        keep(&mut c);
        keep(&mut c);
        assert_eq!(c.page().talk.notes, "Say hello\n");
        c.undo();
        assert_eq!(c.page().talk.notes, "");
        assert!(!c.can_undo());
    }
}
