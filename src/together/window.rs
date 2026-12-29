//! The window: what there is to choose on the left, and on the right the board that is shared and
//! who is at it. Under them is what will happen.

use super::cursors::{self, person};
use super::net::join_code::Code;
use super::net::{Ask, Whence};
use super::room::HOST;
use super::wire::{Person, tidy};
use super::{Left, Level, Session, WAIT, conclude, country, host_controls, join, leave, share};
use crate::app_settings::Set;
use crate::canvas::Canvas;
use crate::export::window::placed;
use crate::file;
use crate::file::import::said;
use crate::interface::dialog_controls::{button, icon, icon_button, raised, switch};
use crate::interface::dialog_frame::Window;
use crate::interface::dialog_parts::{
    FIELD, FOOT, Icon, MARGIN, PANEL, TITLE, TOOLS, desk, done, dropdown, framed, item,
    main_button, pane, segmented, soft, title,
};
use crate::interface::loading_indicator::Wait;
use crate::interface::motion::{FALL, HOVER, Paced};
use crate::interface::panel_controls::{BIN, CHECK, label, off};
use crate::interface::theme::area::{Area, TOGETHER};
use crate::pages::overview;
use rune::{
    Align, El, Key, KeyEvent, LiveRegion, ScrollSpec, Side, TextEdit, TextStyle, Transition, Tx,
    col, el, row, text, text_input,
};
use std::time::Duration;

const KEY: &str = "together";
const NAME: &str = "together-name";
const CODE: &str = "together-code";
pub(super) const COPY: &str = "together-copy";
const START: &str = "together-start";
const DONE: &str = "together-close";
const HOSTS: &str = "together-host";
const JOINS: &str = "together-join";
const CANCEL: &str = "together-cancel";
const REMOVE: &str = "together-remove";
/// The level of everybody, as a person's have the id in them.
const ALL: &str = "together-level-all";
/// What the user goes by, and whether they hide where they are, in the preferences.
const CALLED: &str = "together-name";
const MASKED: &str = "together-masked";

const WIDTH: f32 = 1160.0;
const HEIGHT: f32 = 800.0;
/// The choices beside the board, and the least width with room for both.
const COLUMN: f32 = 400.0;
const BOTH: f32 = 860.0;
const PAD: f32 = 18.0;
/// The line under the board, and the least height of the board among other things.
const STRIP: f32 = 48.0;
const LOW: f32 = 200.0;
/// The button beside the code to type.
const PASTE: f32 = 84.0;
/// A person's row, and the list of levels.
const ROW: f32 = 54.0;
const LEVEL: f32 = 128.0;
/// Seconds the button says that the code was copied.
const SAYS: f64 = 2.0;
/// The least width with room for a person's address beside their level.
const ROOMY: f32 = 460.0;

const GLOBE: Icon = &[
    "M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18zM3 12h18M12 3c5.5 5.5 5.5 12.5 0 18M12 3c-5.5 5.5-5.5 12.5 0 18",
];
/// An eye that is crossed out.
const HIDDEN: Icon = &[
    "M10.6 6.1A9.5 9.5 0 0 1 12 6c5 0 8.5 3.8 9.7 6a13 13 0 0 1-2.4 3M6.5 7.7A13 13 0 0 0 2.3 12C3.5 14.2 7 18 12 18a9.6 9.6 0 0 0 4.5-1.1",
    "M4 4l16 16",
];

/// The open window.
pub struct Dialog {
    joining: bool,
    name: TextEdit,
    code: TextEdit,
    masked: bool,
    /// The field that has the keyboard.
    typing: Option<&'static str>,
    /// Why it did not work out.
    trouble: Option<String>,
    /// Whose level is being picked, or everybody's.
    menu: Option<Option<u64>>,
    /// Who is about to be removed.
    asked: Option<u64>,
    /// The clock until which the code counts as just copied.
    copied: Option<f64>,
    /// What the next timer and the next vote begin with.
    pub(super) minutes: u32,
    pub(super) each: u32,
    pub(super) nameless: bool,
}

impl Dialog {
    /// Whether what is typed is all of a code.
    fn whole(&self) -> bool {
        Code::read(&self.code.text).is_some()
    }
}

/// What whoever is here goes by until they say otherwise: what their account is called.
fn account() -> String {
    let name = ["USERNAME", "USER"].into_iter().find_map(|key| std::env::var(key).ok());
    tidy(&name.unwrap_or_default(), 40)
}

fn area() -> Area {
    Area::new(crate::app_settings::colors(TOGETHER))
}

fn shown(c: &Canvas) -> Option<&Dialog> {
    c.together.as_ref().or(c.together_shell.leaving.as_ref())
}

pub(super) fn tell(c: &mut Canvas, change: impl FnOnce(&mut Dialog)) {
    if let Some(dialog) = &mut c.together {
        change(dialog);
    }
}

pub fn open(c: &mut Canvas, tx: &mut Tx) {
    file::take_typed(c);
    c.finish_work();
    c.settle_paper();
    c.put_down();
    c.overview = false;
    let prefs = c.presets.prefs();
    let name = prefs.get(CALLED).filter(|name: &String| !name.is_empty());
    c.together = Some(Dialog {
        joining: false,
        name: TextEdit::new(name.unwrap_or_else(account)),
        code: TextEdit::default(),
        masked: prefs.get(MASKED).unwrap_or(false),
        typing: None,
        trouble: None,
        menu: None,
        asked: None,
        copied: None,
        minutes: 5,
        each: 3,
        nameless: true,
    });
    c.together_shell.leaving = None;
    let first = match &c.session {
        None => START,
        Some(session) if session.hosting => COPY,
        Some(_) => DONE,
    };
    tx.focus_when_shown(first, tx.focus_visible());
}

/// Puts the window away, and gives up on what has not begun. Nobody can work on the board while
/// another is about to take its place.
pub fn close(c: &mut Canvas, tx: &mut Tx) {
    if let Some(dialog) = c.together.take() {
        if c.session.as_ref().is_some_and(|session| !session.live()) {
            leave(c);
        }
        c.together_shell.leaving = Some(dialog);
        file::prompts::back_to_button(tx);
    }
}

/// Tells why there is no session after all.
pub(super) fn trouble(c: &mut Canvas, words: String, tx: &mut Tx) {
    match &mut c.together {
        Some(dialog) => {
            let to = if dialog.joining { CODE } else { START };
            tx.focus_when_shown(to, tx.focus_visible());
            dialog.trouble = Some(words);
        }
        None => file::parted(c, tr!("together.window.the_board_is_not_shared"), words, tx),
    }
}

/// Keeps what was typed for the next time, and returns the name.
fn remember(c: &mut Canvas) -> String {
    let Some(dialog) = &mut c.together else {
        return String::new();
    };
    dialog.trouble = None;
    let (name, masked) = (tidy(&dialog.name.text, 40), dialog.masked);
    let prefs = c.presets.prefs_mut();
    // Only a convenience, so a disk that refuses is no reason to say anything.
    let _ = prefs.set(CALLED, &name);
    let _ = prefs.set(MASKED, &masked);
    name
}

fn start(c: &mut Canvas, tx: &mut Tx) {
    if c.session.is_some() {
        return;
    }
    let name = remember(c);
    let masked = c.together.as_ref().is_some_and(|dialog| dialog.masked);
    share(c, name, masked);
    tx.focus_when_shown(CANCEL, tx.focus_visible());
}

/// Goes to the board the code is for, once what is on this one is safe.
fn go(c: &mut Canvas, tx: &mut Tx) {
    let Some(dialog) = &c.together else { return };
    if c.session.is_some() {
        return;
    }
    // The line under it says what is wrong with it.
    if !dialog.whole() {
        return tx.focus(CODE, tx.focus_visible());
    }
    file::make_way(c, tx);
}

/// Connects now that the board here may go.
pub fn connect(c: &mut Canvas, tx: &mut Tx) {
    let code = (c.together.as_ref()).and_then(|dialog| Code::read(&dialog.code.text));
    let Some(code) = code.filter(|_| c.session.is_none()) else {
        return;
    };
    let name = remember(c);
    let masked = c.together.as_ref().is_some_and(|dialog| dialog.masked);
    join(c, code, name, masked);
    tx.focus_when_shown(CANCEL, tx.focus_visible());
}

fn stop(c: &mut Canvas, tx: &mut Tx) {
    let Some(session) = &c.session else { return };
    let hosting = session.hosting;
    if !session.live() {
        return leave(c);
    }
    let words = match (conclude(c, tx), hosting) {
        (_, true) => tr!("together.window.you_stopped_sharing_this_board").into(),
        (Left::Closed, _) => tr!("together.you_left_the_board_was_closed").into(),
        (Left::Whole, _) => tr!("together.window.you_left_the_board_stays_here_as").to_owned(),
        (Left::Part, _) => format!(
            "{}. {}",
            tr!("together.window.you_left_the_board_stays_here_as"),
            tr!("together.private_notes_did_not_come_along")
        ),
    };
    close(c, tx);
    c.say(words);
}

/// Gives up on what has not begun, or else puts the window away.
fn cancel(c: &mut Canvas, tx: &mut Tx) {
    if c.session.is_some() {
        stop(c, tx);
    } else {
        close(c, tx);
    }
}

/// Puts what was copied in the place of the code.
fn paste(_: &mut Canvas, tx: &mut Tx) {
    tx.read_clipboard(|c: &mut Canvas, content, _| {
        let words = tidy(content.text(), 400);
        tell(c, |dialog| {
            dialog.code = TextEdit::new(words);
            dialog.trouble = None;
        });
    });
}

fn copy(c: &mut Canvas, tx: &mut Tx) {
    if let Some(code) = c.session.as_ref().and_then(|session| session.code.clone()) {
        tx.copy(code);
        let until = tx.clock() + SAYS;
        tell(c, |dialog| dialog.copied = Some(until));
    }
}

/// Runs each frame: the button goes back to what it said before.
pub(super) fn step(c: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    let Some(dialog) = &mut c.together else {
        return false;
    };
    let Some(until) = dialog.copied else {
        return false;
    };
    if clock < until {
        tx.wake_after(Duration::from_secs_f64(until - clock));
        return false;
    }
    dialog.copied = None;
    true
}

/// Every key goes through here while the window is open, so none reaches the board.
pub fn press(c: &mut Canvas, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key != Key::Escape {
        return false;
    }
    let Some(dialog) = &mut c.together else {
        return false;
    };
    if let Some(who) = dialog.menu.take() {
        tx.focus(level_key(who), tx.focus_visible());
    } else if dialog.asked.take().is_none() {
        close(c, tx);
    }
    true
}

pub fn view(c: &Canvas, window: (f32, f32)) -> Option<El> {
    let dialog = shown(c)?;
    let a = &area();
    let rect = placed(window, [WIDTH, HEIGHT]);
    let [_, _, width, height] = rect;
    let live = super::live(c);
    let waits = c.session.as_ref().filter(|session| !session.live());
    let content = if width >= BOTH {
        let field = COLUMN - 2.0 * PAD;
        let options = match live {
            // They are cards, each with room of its own under it.
            Some(session) => vec![col().children(host_controls::sections(c, dialog, session, field, a))],
            None => vec![form(dialog, waits.is_some(), field, a)],
        };
        let wide = width - COLUMN;
        let high = (height - TOOLS - FOOT).max(0.0);
        let (heading, middle) = match (live, waits) {
            (Some(session), _) => {
                let all = people(c, dialog, session, [wide, high], true, a);
                (gathered(session), sheet("together-room", [wide, high], all))
            }
            (None, Some(session)) => (String::new(), desked(wide, wait(c, session, [wide, high], a), high, a)),
            (None, None) => {
                let words = if dialog.joining {
                    tr!("together.window.this_board_makes_way_for_the_host_s")
                } else {
                    tr!("together.window.what_the_others_will_see")
                };
                (words.into(), preview(c, dialog, [wide, high], a))
            }
        };
        let bar = row()
            .size(wide, TOOLS)
            .pl(PAD)
            .pr(10.0)
            .gap(8.0)
            .items_center()
            .child(heading_of(heading, a).grow(1.0).shrink())
            .children(live.and_then(|session| everybody(dialog, session, a)))
            .child(done(DONE, a, close));
        row()
            .child(
                col()
                    .size(COLUMN, height)
                    .child(title(tr!("file.menu.realtime_collaboration"), PAD, a).w(COLUMN))
                    .child(sheet(
                        if live.is_some() { "together-options" } else { "together-form" },
                        [COLUMN, height - TITLE],
                        options,
                    )),
            )
            .child(
                pane(wide, height, a)
                    .child(bar)
                    .child(middle)
                    .child(foot(c, dialog, wide, a)),
            )
    } else {
        let size = [width, (height - TITLE - FOOT).max(0.0)];
        let field = (width - 2.0 * PAD).max(0.0);
        let middle = match (live, waits) {
            (Some(session), _) => {
                let mut all = people(c, dialog, session, size, false, a);
                all.push(col().children(host_controls::sections(c, dialog, session, field, a)));
                sheet("together-room", size, all)
            }
            (None, Some(session)) => wait(c, session, size, a),
            (None, None) => {
                let board = board(c, dialog, [field, LOW], a);
                sheet("together-form", size, [form(dialog, false, field, a), board])
            }
        };
        col()
            .child(
                title(tr!("file.menu.realtime_collaboration"), PAD, a)
                    .w(width)
                    .child(
                        done(DONE, a, close).absolute(width - 12.0 - FIELD, (TITLE - FIELD) / 2.0),
                    ),
            )
            .child(middle)
            .child(foot(c, dialog, width, a))
    };
    let shell = Window {
        key: KEY,
        name: tr!("file.menu.realtime_collaboration"),
        way: &c.together_shell.way,
        open: c.together.is_some(),
        rect,
        content,
    };
    Some(shell.view(c, window, a))
}

/// Words that explain something.
pub(super) fn note(words: impl Into<String>, a: &Area) -> El {
    label(words, 12.5, a.quiet).wrap()
}

/// What stands over a control.
fn head(words: impl Into<String>, a: &Area) -> El {
    text(words.into())
        .font(TextStyle::new(14.0, 500.0))
        .color(a.ink)
}

/// What stands over the visual side, or a part of it.
fn heading_of(words: String, a: &Area) -> El {
    text(words)
        .font(TextStyle::new(15.0, 600.0))
        .color(a.ink)
        .truncate()
}

/// A part of the window that scrolls.
fn sheet(key: &'static str, [w, h]: [f32; 2], inside: impl IntoIterator<Item = El>) -> El {
    col()
        .key(key)
        .size(w, h.max(0.0))
        .px(PAD)
        .pt(4.0)
        .pb(20.0)
        .gap(18.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(20.0)
        .children(inside)
}

/// Something to type in one line, with its name above, maybe a button beside it, and what there is
/// to know about it under it.
#[allow(clippy::too_many_arguments)]
fn typed(
    key: &'static str,
    name: &'static str,
    hint: &'static str,
    edit: &TextEdit,
    [on, ok]: [bool; 2],
    width: f32,
    a: &Area,
    field: fn(&mut Dialog) -> &mut TextEdit,
    enter: fn(&mut Canvas, &mut Tx),
    beside: Option<El>,
    about: El,
) -> El {
    let whole = width;
    let width = width - if beside.is_some() { PASTE + 8.0 } else { 0.0 };
    let input = text_input(edit, TextStyle::new(13.5, 500.0))
        .single_line()
        .key(key)
        .label(name)
        .invalid(!ok)
        .placeholder(hint, a.quiet)
        .absolute(3.0, 0.0)
        .size(width - 6.0, FIELD)
        .padding(9.0)
        .color(a.ink)
        .on_focus_change(move |c: &mut Canvas, focused, _: &mut Tx| {
            tell(c, |dialog| {
                if focused {
                    dialog.typing = Some(key);
                } else if dialog.typing == Some(key) {
                    dialog.typing = None;
                }
            });
        })
        .on_edit_opt(move |c: &mut Canvas| c.together.as_mut().map(field))
        .on_submit(enter);
    let input = framed(el().size(width, FIELD), on, ok, a)
        .motion(HOVER.spring())
        .child(input);
    col()
        .w(whole)
        .gap(7.0)
        .child(head(name, a))
        .child(row().gap(8.0).child(input).children(beside))
        .child(about.w(whole))
}

/// Hosting or joining, before there is a session. Nothing of it can be changed while that is under
/// way.
fn form(dialog: &Dialog, held: bool, wide: f32, a: &Area) -> El {
    let joining = dialog.joining;
    let which = segmented(
        tr!("together.window.what_to_do"),
        [
            (HOSTS, tr!("together.window.host_this_board")),
            (JOINS, tr!("together.window.join_a_board")),
        ],
        usize::from(joining),
        wide,
        a,
        |c, i| {
            tell(c, |dialog| {
                dialog.joining = i == 1;
                dialog.trouble = None;
            });
        },
    );
    let about = if joining {
        tr!("together.window.work_on_somebody_else_s_board_it")
    } else {
        tr!("together.window.share_the_board_you_have_open_everybody")
    };
    let enter = if joining { go } else { start };
    let on = |key| dialog.typing == Some(key);
    let mut all = vec![col().gap(10.0).child(which).child(note(about, a).w(wide))];
    all.extend(dialog.trouble.as_ref().map(|words| {
        el().key("together-trouble")
            .w(wide)
            .px(14.0)
            .py(11.0)
            .radius(PANEL)
            .fill(a.alarm())
            .border(1.0, a.danger)
            .role("alert")
            .live_region(LiveRegion::Assertive)
            .transition(Transition::opacity().paced(HOVER, HOVER))
            .child(
                label(words.clone(), 13.5, a.ink)
                    .w((wide - 28.0).max(0.0))
                    .wrap(),
            )
    }));
    if joining {
        let empty = dialog.code.text.trim().is_empty();
        let whole = dialog.whole();
        let told = if empty {
            note(tr!("together.window.the_host_copies_it_from_this_window"), a)
        } else if whole {
            row()
                .gap(6.0)
                .items_center()
                .child(icon(CHECK, 14.0, a.readout))
                .child(label(tr!("together.window.this_is_a_whole_code"), 12.5, a.readout))
        } else {
            label(tr!("together.window.this_is_not_a_whole_code_copy"), 12.5, a.warning).wrap()
        };
        let paste = button("together-paste", tr!("edit.paste"), a, paste)
            .size(PASTE, FIELD)
            .px(0.0)
            .center();
        all.push(typed(
            CODE,
            tr!("tools.code"),
            tr!("together.window.paste_the_code_from_the_host"),
            &dialog.code,
            [on(CODE), empty || whole],
            wide,
            a,
            |dialog| &mut dialog.code,
            enter,
            Some(paste),
            told.role("status").live_region(LiveRegion::Polite),
        ));
    }
    all.push(typed(
        NAME,
        tr!("together.window.your_name"),
        "",
        &dialog.name,
        [on(NAME), true],
        wide,
        a,
        |dialog| &mut dialog.name,
        enter,
        None,
        note(tr!("together.window.what_the_others_see_beside_your_pointer"), a),
    ));
    let words = match (joining, dialog.masked) {
        (true, true) => {
            tr!("together.window.you_connect_through_a_relay_only_and")
        }
        (true, false) => tr!("together.window.the_host_sees_your_ip_address_and"),
        (false, true) => {
            tr!("together.window.everybody_reaches_you_through_a_relay_only")
        }
        (false, false) => {
            tr!("together.window.mugen_finds_a_direct_way_to_the")
        }
    };
    let flip = switch(
        "together-mask",
        tr!("together.window.hide_my_ip_address"),
        dialog.masked,
        0.0,
        a,
        |c, _| tell(c, |dialog| dialog.masked = !dialog.masked),
    );
    let told = col()
        .grow(1.0)
        .shrink()
        .gap(3.0)
        .child(head(tr!("together.window.hide_my_ip_address"), a))
        .child(note(words, a).w((wide - 58.0).max(0.0)));
    all.push(row().w(wide).gap(16.0).child(told).child(flip));
    let all = col()
        .w(wide)
        .gap(20.0)
        .opacity(if held { 0.45 } else { 1.0 })
        .opacity_motion(HOVER)
        .children(all);
    if held { all.inert() } else { all }
}

/// Something on a desk that fills the visual side.
fn desked(wide: f32, inside: El, high: f32, a: &Area) -> El {
    let size = [wide - 2.0 * MARGIN, high];
    row().px(MARGIN).child(desk(size, a).center().child(inside))
}

/// What is about to be shared, or to make way for the board of somebody else.
fn preview(c: &Canvas, dialog: &Dialog, [w, h]: [f32; 2], a: &Area) -> El {
    let size = [w - 2.0 * MARGIN, (h - STRIP).max(1.0)];
    let pages = c.pages().len();
    let count = (pages > 1).then(|| {
        label(crate::interface::i18n::count(pages, "count.page", "count.pages"), 12.5, a.quiet)
    });
    let strip = row()
        .size(w, STRIP)
        .px(MARGIN)
        .gap(12.0)
        .items_center()
        .justify_center()
        .child(
            text(c.page().name.clone())
                .font(TextStyle::new(13.5, 540.0))
                .color(a.ink)
                .shrink()
                .truncate(),
        )
        .children(count);
    col()
        .size(w, h)
        .child(row().px(MARGIN).child(board(c, dialog, size, a)))
        .child(strip)
}

/// The open page as it looks now, with the pointers of the others where they are. Before anybody
/// can be there it has that of whoever is about to share it.
fn board(c: &Canvas, dialog: &Dialog, size: [f32; 2], a: &Area) -> El {
    const AIR: f64 = 0.06;
    let page = c.page();
    let from = overview::whole(page, size, AIR, c.viewport().0);
    let mut over = cursors::view(c, &from);
    if c.session.is_none() && !dialog.joining {
        let name = match tidy(&dialog.name.text, 40) {
            // What the others get to see then.
            name if name.is_empty() => "Host".into(),
            name => name,
        };
        let own = cursors::pointer(Some(name), cursors::color(c, 0));
        over.push(own.absolute((size[0] * 0.56).round(), (size[1] * 0.52).round()));
    }
    desk(size, a)
        .key("together-board")
        .role("img")
        .label(page.name.clone())
        .child(el().absolute(0.0, 0.0).child(overview::kept(c, page, KEY, size, AIR)))
        .children(over)
}

/// The other side has not answered yet.
fn wait(c: &Canvas, session: &Session, [w, h]: [f32; 2], a: &Area) -> El {
    let slow = c.loader.wait(WAIT) == Wait::Long;
    let more = match session.hosting {
        _ if !slow => "",
        true => tr!("together.window.the_way_out_to_the_internet_takes"),
        false => tr!("together.window.two_computers_behind_routers_can_take_a"),
    };
    col()
        .size((w - 2.0 * MARGIN).max(0.0), h)
        .px(24.0)
        .gap(6.0)
        .items_center()
        .justify_center()
        .child(c.loader.mark(76.0).mb(14.0))
        .child(
            text(session.doing())
                .font(TextStyle::new(15.0, 600.0))
                .color(a.ink)
                .role("status")
                .live_region(LiveRegion::Polite),
        )
        .child(label(more, 13.0, a.quiet).align(Align::Center).wrap().min_h(18.0))
}

/// How many are at the board.
fn gathered(session: &Session) -> String {
    tr!("together.window.at_this_board_name", name = session.people.len())
}

/// What all guests can do, for the host to change at once.
fn everybody(dialog: &Dialog, session: &Session, a: &Area) -> Option<El> {
    if !session.hosting || session.people.len() < 3 {
        return None;
    }
    let mut levels = session
        .people
        .iter()
        .filter(|p| p.id != HOST)
        .map(|p| p.level);
    let first = levels.next();
    let same = first.filter(|first| levels.all(|level| level == *first));
    let now = same.map_or(tr!("together.window.different"), Level::name);
    Some(dropdown(
        ALL,
        tr!("together.window.what_everybody_can_do"),
        now.into(),
        tr!("settings.all").into(),
        LEVEL + 34.0,
        dialog.menu == Some(None),
        a,
        |c, _| tell(c, |dialog| dialog.menu = Some(None)),
    ))
}

/// The code to send and who is at the board. In a wide window the board itself is under them, and
/// in another one their number is over them.
fn people(
    c: &Canvas,
    dialog: &Dialog,
    session: &Session,
    [w, h]: [f32; 2],
    roomy: bool,
    a: &Area,
) -> Vec<El> {
    let wide = (w - 2.0 * PAD).max(0.0);
    let count = session.people.len();
    let alone = session.hosting && count < 2;
    let mut all = Vec::new();
    all.extend((session.code.as_ref()).map(|code| self::code(dialog, session, code, wide, a)));
    if !roomy {
        all.push(
            row()
                .w(wide)
                .h(FIELD)
                .items_center()
                .child(heading_of(gathered(session), a).grow(1.0).shrink())
                .children(everybody(dialog, session, a)),
        );
    }
    let rows = session
        .people
        .iter()
        .map(|one| line(dialog, session, one, wide, a));
    all.push(
        col()
            .key("together-people")
            .role("list")
            .label(tr!("together.window.people_at_this_board"))
            .w(wide)
            .gap(6.0)
            .children(rows),
    );
    if alone {
        all.push(
            note(
                tr!("together.window.nobody_else_is_here_yet_whoever_has"),
                a,
            )
            .w(wide),
        );
    }
    if roomy {
        // What is over it takes about this much. The rest is the board's, and it all scrolls if
        // that is too little.
        let code = if session.code.is_some() { 174.0 } else { 0.0 };
        let rows = count as f32 * (ROW + 6.0) + 18.0;
        let taken = 60.0 + code + rows + if alone { 36.0 } else { 0.0 };
        let size = [wide, (h - taken).clamp(LOW, 480.0)];
        all.push(
            col()
                .gap(8.0)
                .child(head(c.page().name.clone(), a).w(wide).truncate())
                .child(board(c, dialog, size, a)),
        );
    }
    all
}

/// The code, with a button to copy it. While one hosts, nothing in the window stands out more.
fn code(dialog: &Dialog, session: &Session, code: &str, wide: f32, a: &Area) -> El {
    const BUTTON: f32 = 150.0;
    const HIGH: f32 = 46.0;
    const SIDE: f32 = 16.0;
    let inner = (wide - 2.0 * SIDE).max(0.0);
    let beside = wide >= ROOMY;
    let copied = dialog.copied.is_some();
    let words = if session.renewed {
        tr!("together.window.this_is_a_new_code_the_old")
    } else {
        tr!("together.window.send_it_to_whoever_should_join_it")
    };
    let shown = el()
        .size(if beside { inner - BUTTON - 10.0 } else { inner }, HIGH)
        .px(14.0)
        .radius(PANEL)
        .fill(a.sunk(0.24))
        .border(1.0, a.line())
        .justify_center()
        .child(label(code, 15.0, a.ink).truncate());
    let button = main_button(
        COPY,
        if copied {
            tr!("settings.rows.copied")
        } else {
            tr!("together.window.copy_code")
        }
        .into(),
        a,
        copy,
    )
    .size(if beside { BUTTON } else { inner }, HIGH)
    .px(0.0);
    let line = if beside { row() } else { col() };
    col()
        .w(wide)
        .px(SIDE)
        .py(SIDE)
        .gap(12.0)
        .radius(PANEL)
        .fill(a.card())
        .child(heading_of(tr!("together.window.invite_others_with_this_code").into(), a).w(inner))
        .child(line.gap(10.0).child(shown).child(button))
        .child(note(words, a).w(inner))
}

fn level_key(who: Option<u64>) -> String {
    who.map_or(ALL.into(), |id| format!("together-level-{id}"))
}

/// Somebody at the board, and what the host can do about it.
fn line(dialog: &Dialog, session: &Session, one: &Person, wide: f32, a: &Area) -> El {
    let id = one.id;
    let asked = session.hosting && dialog.asked == Some(id);
    let role = match (id == session.you, id == HOST) {
        (true, true) => tr!("together.window.you_host"),
        (true, false) => tr!("together.window.you"),
        (false, true) => tr!("together.window.host"),
        _ => "",
    };
    let name = if asked {
        tr!("together.window.remove_name_now", name = one.name)
    } else {
        format!("{}{role}", one.name)
    };
    let under = if asked {
        Some(note(tr!("together.window.the_code_changes_so_they_cannot"), a))
    } else {
        (session.hosting && id != HOST).then(|| whence(session, id, a))
    };
    let named = col()
        .grow(1.0)
        .shrink()
        .gap(1.0)
        .child(
            text(name)
                .font(TextStyle::new(14.0, 560.0))
                .color(a.ink)
                .truncate(),
        )
        .children(under);
    let hue = el()
        .size(12.0, 12.0)
        .radius(6.0)
        .fill(person(one.hue, a.is_bright()));
    let row = row()
        .key(format!("together-person-{id}"))
        .role("listitem")
        .label(one.name.clone())
        .w(wide)
        .min_h(ROW)
        .py(7.0)
        .pl(14.0)
        .pr(9.0)
        .gap(12.0)
        .items_center()
        .radius(PANEL)
        .fill(a.card())
        .transition(Transition::offset(0.0, 8.0).combined(Transition::opacity()))
        .child(hue)
        .child(named);
    if !session.hosting || id == HOST {
        return row.child(label(one.level.name(), 12.5, a.quiet).mr(6.0));
    }
    if asked {
        let kick = soft(REMOVE, tr!("tools.remove"), a, move |c, _| {
            if let Some(session) = &c.session {
                session.ask(Ask::Kick(id));
            }
            tell(c, |dialog| dialog.asked = None);
        });
        let keep = soft("together-keep", tr!("tools.keep"), a, |c, _| {
            tell(c, |dialog| dialog.asked = None);
        });
        return row.child(keep).child(kick);
    }
    let level = dropdown(
        level_key(Some(id)),
        tr!("together.window.what_they_can_do"),
        one.level.name().into(),
        String::new(),
        if wide < ROOMY { LEVEL - 12.0 } else { LEVEL },
        dialog.menu == Some(Some(id)),
        a,
        move |c, _| tell(c, |dialog| dialog.menu = Some(Some(id))),
    );
    let name = tr!("together.window.remove_name", name = one.name);
    let remove = icon_button(
        format!("together-remove-{id}"),
        name,
        BIN,
        [34.0, 16.0],
        a,
        move |c, tx| {
            tell(c, |dialog| dialog.asked = Some(id));
            tx.focus_when_shown("together-keep", tx.focus_visible());
        },
    );
    row.child(level).child(remove)
}

/// Where somebody comes from: their address with a flag, or that it is hidden.
fn whence(session: &Session, id: u64, a: &Area) -> El {
    let from = session.whence.get(&id).copied().unwrap_or(Whence::Unknown);
    let sign = |paths| icon(paths, 13.0, a.quiet).a11y_hidden();
    let (sign, words) = match from {
        Whence::Hidden => (sign(HIDDEN), tr!("together.window.hidden").to_owned()),
        Whence::Unknown => (sign(GLOBE), tr!("together.window.not_known_yet").to_owned()),
        Whence::Address(ip) => {
            let code = country::of(ip);
            let flag = code.and_then(|code| Some((code, country::flag(code)?)));
            let flag = flag.map(|(code, (pixels, wide))| {
                let name = String::from_utf8_lossy(&code).into_owned();
                el().size((11.0 * wide).clamp(8.0, 24.0), 11.0)
                    .pixels(&pixels)
                    .role("img")
                    .label(name.clone())
                    .help(name)
            });
            (flag.unwrap_or_else(|| sign(GLOBE)), ip.to_string())
        }
    };
    row()
        .gap(6.0)
        .items_center()
        .child(sign)
        .child(label(words, 12.5, a.quiet).truncate())
}

/// What the button will do, or what comes of leaving, in one line and a quieter one.
fn summary(c: &Canvas, dialog: &Dialog) -> [String; 2] {
    if let Some(session) = super::live(c) {
        let keeps = session.state.rules.keeps;
        if session.hosting {
            let then = match keeps {
                _ if session.people.len() < 2 => "",
                true => tr!("together.window.when_you_stop_guests_keep_a_copy"),
                false => tr!("together.window.when_you_stop_the_board_closes"),
            };
            return [tr!("together.window.you_are_hosting_this_board").into(), then.into()];
        }
        let host = session.people.iter().find(|person| person.id == HOST);
        let first = host.map(|host| tr!("together.you_are_on_name_s_board_now", name = host.name));
        let then = if keeps {
            tr!("together.you_keep_a_copy")
        } else {
            tr!("together.no_copy_stays_with_you")
        };
        return [first.unwrap_or_default(), then.into()];
    }
    if !dialog.joining {
        let pages = crate::interface::i18n::count(c.pages().len(), "count.page", "count.pages");
        return [
            tr!("together.window.shares_this_whole_board_name", name = pages),
            tr!("together.window.you_get_a_code_to_send").into(),
        ];
    }
    let first = if dialog.whole() {
        tr!("together.window.joins_the_host_s_board")
    } else {
        tr!("together.window.paste_the_code_you_got_from_the")
    };
    let then = if file::unsaved(c) {
        tr!("together.window.mugen_asks_first_whether_to_save")
    } else if c.has_content() {
        tr!("import.window.takes_the_place_of_the_open_board")
    } else {
        ""
    };
    [first.into(), then.into()]
}

/// The bar with the buttons.
fn foot(c: &Canvas, dialog: &Dialog, width: f32, a: &Area) -> El {
    let bar = row()
        .size(width, FOOT)
        .pl(PAD)
        .pr(16.0)
        .gap(8.0)
        .items_center()
        .child(said(summary(c, dialog), a).grow(1.0).shrink());
    if let Some(session) = super::live(c) {
        let ends = if session.hosting {
            tr!("together.window.stop_hosting")
        } else {
            tr!("settings.told.leave")
        };
        return bar.child(soft("together-stop", ends, a, stop));
    }
    let main = if dialog.joining {
        main_button("together-go", tr!("together.window.join").into(), a, go)
    } else {
        main_button(START, tr!("together.window.start_hosting").into(), a, start)
    };
    let ready = c.session.is_none() && (!dialog.joining || dialog.whole());
    bar.child(soft(CANCEL, tr!("common.cancel"), a, cancel))
        .child(off(main, !ready))
}

/// The levels to pick from, which hang from somebody's.
pub fn popup(c: &Canvas) -> Option<El> {
    let who = c.together.as_ref()?.menu?;
    let session = c.session.as_ref().filter(|s| s.hosting && s.live())?;
    // They may just have left.
    if who.is_some_and(|who| session.people.iter().all(|person| person.id != who)) {
        return None;
    }
    let now = |level: Level| {
        let mut all = session.people.iter().filter(|p| match who {
            Some(who) => p.id == who,
            None => p.id != HOST,
        });
        all.all(|person| person.level == level)
    };
    let a = &area();
    let rows = Level::ALL.map(|level| {
        let on = now(level);
        let pick = move |c: &mut Canvas, tx: &mut Tx| {
            if let Some(session) = &c.session {
                session.ask(Ask::Level(who, level));
            }
            tell(c, |dialog| dialog.menu = None);
            tx.focus(level_key(who), tx.focus_visible());
        };
        let about = match level {
            Level::Edit => tr!("together.window.everything_on_the_board"),
            Level::Draw => tr!("together.window.add_things_and_change_their_own"),
            Level::View => tr!("together.window.look_around"),
        };
        let key = format!("together-pick-{}", level as u8);
        item(key, level.name(), on, 48.0, a, pick)
            .child(
                col()
                    .grow(1.0)
                    .gap(1.0)
                    .child(label(level.name(), 13.5, a.ink))
                    .child(label(about, 12.0, a.quiet)),
            )
            .children(on.then(|| icon(CHECK, 14.0, a.accent)))
    });
    let key = level_key(who);
    Some(
        raised(a)
            .key("together-levels")
            .role("dialog")
            .label(tr!("together.window.what_they_can_do"))
            .modal(true, |c: &mut Canvas| tell(c, |dialog| dialog.menu = None))
            .focus_return(key.clone())
            .transition(
                Transition::offset(0.0, -8.0)
                    .combined(Transition::opacity())
                    .paced(HOVER.of(Set::Menus), HOVER),
            )
            .transition_motion(FALL, HOVER.of(Set::Menus))
            .child(
                col()
                    .role("listbox")
                    .label(tr!("together.window.what_they_can_do"))
                    .w(258.0)
                    .padding(6.0)
                    .children(rows),
            )
            .anchored_fit(key, Side::Bottom, Align::End, 4.0),
    )
}
