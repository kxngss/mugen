//! Working on one board with others who are somewhere else. Whoever shares theirs is the host, whose
//! board it stays. The others see it as if they sat there too, each with a camera, a page and
//! tools of their own. Without a session nothing here runs and nothing is connected.

pub mod country;
pub mod cursors;
mod follow_host;
mod host_controls;
pub mod make_believe;
pub mod marks;
mod net;
mod room;
pub mod rules;
#[cfg(test)]
mod tests;
pub mod shared_document;
pub mod status_chips;
mod window;
mod wire;

pub use net::finish;
pub use window::{Dialog, connect, open, popup, press, view};

use crate::canvas::{Canvas, Tool};
use crate::file::progress::Now;
use crate::object::{Guard, Object};
use crate::{export, file};
use net::join_code::Code;
use net::{Ask, Link, News, Over, Whence};
use room::{HOST, Mirror};
use rules::{Act, Rules, State};
use rune::Tx;
use shared_document::{Doc, Level, Op, spared, split};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::{Sender, TryRecvError};
use std::time::Duration;
use wire::Person;

/// How many can be at one board, each with a colour that is easy to tell from the others.
const MOST_PEOPLE: usize = HUES;
const HUES: usize = crate::interface::theme::PEOPLE[0].len();

/// What to call the work in the loader.
const WAIT: &str = "together";

const VIEW_ONLY: &str = "You can only look at this board";
const DRAW_ONLY: &str = "You can only change what you drew yourself";
const TOO_LARGE: &str = "That is too large to share, so it was taken back";

/// Whose pointers one wants to see.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pointers {
    #[default]
    All,
    Nameless,
    None,
}

/// One's own part in a shared board, from the first try to connect until it is over.
pub struct Session {
    link: Link,
    hosting: bool,
    /// Whether the other side has answered.
    reached: bool,
    /// The board as the host has it. There is none until it is shared.
    mirror: Option<Mirror>,
    /// What others need to come in, for the host. It is another one once somebody was removed.
    code: Option<String>,
    renewed: bool,
    you: u64,
    people: Vec<Person>,
    /// Where the others come from, for the host.
    whence: HashMap<u64, Whence>,
    /// The objects that were made here.
    mine: HashSet<u64>,
    others: cursors::Others,
    /// The board here is not what it should be.
    stale: bool,
    refused: Option<&'static str>,
    /// The count of edits when the board here was given up for another.
    given_up: u64,
    /// What holds for everybody, and the clock when that was heard.
    state: State,
    heard: f64,
    /// The seconds the timer shows.
    ticked: Option<u64>,
    /// Who made which object, and what all who ever came are called.
    authors: HashMap<u64, u64>,
    names: HashMap<u64, String>,
    /// The hidden notes behind what stands in for them, for the host, who has to save them. They
    /// are not to be shown.
    hidden: HashMap<u64, Arc<Object>>,
    /// Changes that were not taken as the board was frozen.
    halted: Vec<Op>,
    course: follow_host::Course,
    /// What one chooses for one's own screen, for as long as the session lasts.
    pointers: Pointers,
    labels: bool,
    /// Whether a click on an object is a vote.
    votes: bool,
    /// Where the news of people who are not there come from, in a clip.
    cast: Option<Sender<News>>,
}

impl Session {
    fn new(link: Link, hosting: bool) -> Self {
        Self {
            link,
            hosting,
            reached: false,
            mirror: None,
            code: None,
            renewed: false,
            you: HOST,
            people: Vec::new(),
            whence: HashMap::new(),
            mine: HashSet::new(),
            others: Default::default(),
            stale: false,
            refused: None,
            given_up: 0,
            state: State::default(),
            heard: 0.0,
            ticked: None,
            authors: HashMap::new(),
            names: HashMap::new(),
            hidden: HashMap::new(),
            halted: Vec::new(),
            course: Default::default(),
            pointers: Pointers::default(),
            labels: false,
            votes: false,
            cast: None,
        }
    }

    /// Whether the board is shared by now.
    pub fn glows(&mut self) -> impl Iterator<Item = &mut crate::tools::laser::Glow> {
        self.others.glows()
    }

    pub fn live(&self) -> bool {
        self.mirror.is_some()
    }

    fn ask(&self, ask: Ask) {
        // If nobody hears it any more, the news say why.
        let _ = self.link.asks.send(ask);
    }

    fn level(&self) -> Level {
        let own = self.people.iter().find(|person| person.id == self.you);
        own.map_or(Level::Edit, |person| person.level)
    }

    /// Whether whoever is here may do something beside drawing.
    fn may(&self, act: Act) -> bool {
        self.state.rules.may(act, (!self.hosting).then(|| self.level()))
    }

    /// Whether a guest is here who can change nothing for now.
    fn frozen(&self) -> bool {
        self.state.frozen && !self.hosting
    }

    /// The whole seconds left on the timer, which is at nothing only once it is over.
    fn seconds(&self, clock: f64) -> Option<u64> {
        let timer = self.state.timer?;
        let gone = if timer.running { (clock - self.heard).max(0.0) } else { 0.0 };
        Some((timer.left as f64 / 1000.0 - gone).max(0.0).ceil() as u64)
    }

    /// What is happening before the board is shared.
    fn doing(&self) -> &'static str {
        match (self.hosting, self.reached) {
            (true, _) => tr!("together.getting_a_code"),
            (false, false) => tr!("together.looking_for_the_host"),
            (false, true) => tr!("together.bringing_the_board_over"),
        }
    }
}

/// Whether whoever is here can only look.
pub fn only_looks(c: &Canvas) -> bool {
    let session = c.session.as_ref().filter(|s| s.live());
    session.is_some_and(|s| s.level() == Level::View || s.frozen())
}

/// The same, which it then says.
pub fn barred(c: &mut Canvas) -> bool {
    let barred = only_looks(c);
    if barred && !halted(c) {
        c.say(crate::interface::i18n::label(VIEW_ONLY));
    }
    barred
}

/// The session as long as the board is shared.
fn live(c: &Canvas) -> Option<&Session> {
    c.session.as_ref().filter(|session| session.live())
}

/// Whether the board is frozen for whoever is here, which it then says.
pub fn halted(c: &mut Canvas) -> bool {
    let frozen = live(c).is_some_and(Session::frozen);
    if frozen {
        c.say(tr!("together.the_board_is_frozen"));
    }
    frozen
}

/// Whether whoever is here shares the board with others.
pub fn hosts(c: &Canvas) -> bool {
    live(c).is_some_and(|session| session.hosting)
}

/// Whether an object is one that only the host can change, and whoever is here is not.
pub fn held(c: &Canvas, object: &Object) -> bool {
    object.guard == Guard::Host && live(c).is_some_and(|session| !session.hosting)
}

/// The hidden notes that the board here has to be saved with.
pub fn hidden(c: &Canvas) -> Option<&HashMap<u64, Arc<Object>>> {
    let hidden = &c.session.as_ref()?.hidden;
    (!hidden.is_empty()).then_some(hidden)
}

/// Whether the board here is only here for as long as the session lasts.
pub fn borrowed(c: &Canvas) -> bool {
    live(c).is_some_and(|session| !session.hosting && !session.state.rules.keeps)
}

/// Whether whoever is here may not take the board or parts of it out of Mugen.
pub fn withheld(c: &Canvas) -> bool {
    live(c).is_some_and(|s| !s.hosting && !s.state.rules.lets_out(s.level()))
}

/// The same, which it then says.
pub fn withholds(c: &mut Canvas) -> bool {
    let withheld = withheld(c);
    if withheld {
        c.say(tr!("together.the_host_does_not_allow_copies"));
    }
    withheld
}

/// How whoever was here left the board.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Left {
    /// It stays, all of it.
    Whole,
    /// It stays, without the private notes of others.
    Part,
    /// It is closed, as no copy may stay.
    Closed,
}

/// Ends one's part in a session that is under way, and leaves nothing of it on the board.
fn conclude(c: &mut Canvas, tx: &mut Tx) -> Left {
    c.finish_work();
    let closes = borrowed(c);
    if !closes {
        catch_up(c, true);
    }
    let Some(session) = c.session.take() else {
        return Left::Whole;
    };
    session.ask(Ask::Leave);
    if closes {
        export::close(c, tx);
        file::vacate(c, tx);
        Left::Closed
    } else if c.unguard(&session.hidden) {
        Left::Part
    } else {
        Left::Whole
    }
}

/// Ends the part of a guest who may not save the board as long as they are at it. It is their own
/// after that.
pub fn part(c: &mut Canvas, tx: &mut Tx) {
    if withheld(c) {
        conclude(c, tx);
    }
}

/// Shares the board that is open.
fn share(c: &mut Canvas, name: String, masked: bool) {
    c.session = Some(Session::new(net::host(name, masked), true));
}

/// Goes to somebody else's board, which then takes the place of this one.
fn join(c: &mut Canvas, code: Code, name: String, masked: bool) {
    c.session = Some(Session {
        given_up: c.stamp().0,
        ..Session::new(net::join(code, name, masked), false)
    });
}

/// Ends whoever is here's part in a session. The board stays.
pub fn leave(c: &mut Canvas) {
    if let Some(session) = c.session.take() {
        session.ask(Ask::Leave);
    }
}

/// Tells the others of changes that were made here, and returns those that may be. The board gets
/// back what it had in place of the rest.
pub fn made(c: &mut Canvas, ops: Vec<Op>) -> Vec<Op> {
    match &mut c.session {
        Some(session) if session.live() => session.make(ops),
        _ => ops,
    }
}

impl Session {
    fn make(&mut self, ops: Vec<Op>) -> Vec<Op> {
        let level = self.level();
        let Some(mirror) = &mut self.mirror else {
            return ops;
        };
        let known = mirror.ids();
        if self.state.frozen && !self.hosting {
            // It comes back with Redo once the board is no longer frozen.
            self.halted.extend(ops);
            self.stale = true;
            return Vec::new();
        }
        let mine = &self.mine;
        let free = |id: u64| mine.contains(&id) || !known.contains(&id);
        // Whoever has none of these around works as if there were no such thing.
        let guards = mirror.guards();
        let shown = (!guards.is_empty()).then(|| mirror.shown());
        let hosting = self.hosting;
        let held = |id: u64| !hosting && guards.get(&id) == Some(&Guard::Host);
        let fixed = |id: u64| held(id) || guards.get(&id) == Some(&Guard::Cover);
        let mut all = Vec::new();
        let mut refused = None;
        for op in &ops {
            if !level.allows(op, free) {
                refused = Some(match level {
                    Level::View => crate::interface::i18n::label(VIEW_ONLY),
                    _ => crate::interface::i18n::label(DRAW_ONLY),
                });
            }
            let Some(mut op) = level.takes(op, free) else {
                continue;
            };
            if let Some(shown) = &shown {
                let (left, trimmed) = spared(&op, shown, fixed, held);
                if trimmed {
                    let covers = spared(&op, shown, |id| fixed(id) && !held(id), |_| false).1;
                    refused = Some(if covers {
                        tr!("together.somebody_s_private_note_is_there")
                    } else {
                        tr!("together.the_host_has_locked_that")
                    });
                }
                let Some(left) = left else {
                    continue;
                };
                op = left;
            }
            if let Op::Objects { drop, put, .. } = &mut op {
                let count = put.len();
                put.retain(|(object, _)| wire::sound(object));
                if put.len() < count {
                    refused = Some(crate::interface::i18n::label(TOO_LARGE));
                }
                if put.is_empty() && drop.is_empty() {
                    continue;
                }
            }
            all.push(op);
        }
        let new = all.iter().flat_map(|op| match op {
            Op::Objects { put, .. } => &put[..],
            _ => &[],
        });
        let new = new.map(|(o, _)| o.id).filter(|id| !known.contains(id));
        self.mine.extend(new);
        for ops in split(all.clone()) {
            let count = mirror.make(ops.clone());
            let _ = self.link.asks.send(Ask::Ops { count, ops });
        }
        if refused.is_some() {
            self.stale = true;
            self.refused = refused;
        }
        all
    }
}

/// Runs each frame: hears from the others, brings the board up to date and tells them where the
/// pointer is.
pub fn poll(c: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    while let Some(session) = &c.session {
        let news = match session.link.news.try_recv() {
            Ok(news) => news,
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => News::Over(Over::Lost),
        };
        hear(c, news, clock, tx);
        changed = true;
    }
    changed |= catch_up(c, false);
    if let Some(words) = c.session.as_mut().and_then(|s| s.refused.take()) {
        c.say(words);
    }
    changed |= tick(c, clock, tx) | follow_host::step(c, clock, tx);
    changed | cursors::step(c, clock, tx) | window::step(c, clock, tx)
}

/// Makes the board here what it should be, if nothing in the hand counts on it staying as it is,
/// or anyway at the `end`.
fn catch_up(c: &mut Canvas, end: bool) -> bool {
    if c.engaged() && !end {
        return false;
    }
    let Some(session) = c.session.as_mut().filter(|session| session.stale) else {
        return false;
    };
    session.stale = false;
    let Some(mirror) = &session.mirror else {
        return false;
    };
    let shown = mirror.shown();
    let halted = if mirror.settled() || end {
        std::mem::take(&mut session.halted)
    } else {
        Vec::new()
    };
    if !session.state.rules.private {
        // The notes themselves are there now.
        session.hidden.clear();
    }
    let page = c.active_page_id();
    c.take(&shown);
    if c.active_page_id() != page {
        c.say(tr!("together.the_page_you_were_on_was_deleted"));
    }
    if !halted.is_empty() {
        c.put_off(&halted);
        c.say(tr!("together.frozen_before_your_last_change"));
    }
    true
}

/// Counts down the timer, once a second for as long as it runs.
fn tick(c: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    let Some(session) = &mut c.session else {
        return false;
    };
    let now = session.seconds(clock);
    if let Some(timer) = session.state.timer.filter(|timer| timer.running)
        && now > Some(0)
    {
        let left = timer.left as f64 / 1000.0 - (clock - session.heard);
        let next = left - (left.ceil() - 1.0);
        tx.wake_after(Duration::from_secs_f64(next.clamp(0.02, 1.0)));
    }
    std::mem::replace(&mut session.ticked, now) != now
}

fn hear(c: &mut Canvas, news: News, clock: f64, tx: &mut Tx) {
    let Some(session) = &mut c.session else {
        return;
    };
    match news {
        News::Code(code) => {
            session.renewed = session.code.replace(code).is_some();
            if !session.renewed {
                offer(c, tx);
            }
        }
        News::Reached => session.reached = true,
        News::Start { you, doc } => arrive(c, you, doc, tx),
        News::Ops(ops) => {
            if let Some(mirror) = &mut session.mirror {
                mirror.hear(&ops);
                session.stale = true;
            }
        }
        News::Ack { count, kept } => {
            let level = session.level();
            let frozen = session.frozen();
            if let Some(mirror) = &mut session.mirror {
                mirror.answer(count, kept);
                session.stale = true;
                if frozen {
                    session.halted.append(&mut mirror.refused);
                }
            }
            if !kept && !frozen {
                session.refused = Some(match level {
                    Level::View => crate::interface::i18n::label(VIEW_ONLY),
                    Level::Draw => crate::interface::i18n::label(DRAW_ONLY),
                    Level::Edit => tr!("together.the_host_could_not_take_that_change"),
                });
            }
        }
        News::People(people) => meet(c, people, tx),
        News::Whence(whence) => session.whence = whence.into_iter().collect(),
        News::Live(who, live) => session.others.hear(who, live, clock),
        News::State(state) => settle(c, state, clock, tx),
        News::Authors { names, of } => {
            session.names.extend(names);
            session.authors.extend(of);
        }
        News::View(view) if view.all => session.course.call = Some(view),
        News::View(view) => session.course.view = Some(view),
        News::Hidden(notes) => {
            for (id, note) in notes {
                match note {
                    Some(note) => session.hidden.insert(id, note),
                    None => session.hidden.remove(&id),
                };
            }
        }
        News::Over(over) => end(c, over, tx),
    }
}

/// Something else holds for everybody from now on.
fn settle(c: &mut Canvas, state: State, clock: f64, tx: &mut Tx) {
    let withheld = withheld(c);
    let Some(session) = &mut c.session else {
        return;
    };
    let had = std::mem::replace(&mut session.state, state);
    session.heard = clock;
    let (frozen, hosting, live) = (session.state.frozen, session.hosting, session.live());
    let Rules { private, keeps, .. } = session.state.rules;
    session.votes &= session.state.vote.as_ref().is_some_and(|vote| vote.open);
    if had.frozen != frozen || had.rules.private != private {
        // Whoever could not see a stroke so far has to get all of it.
        session.others.renew(private);
    }
    if !live {
        return;
    }
    let words = if had.frozen != frozen {
        Some(match (frozen, hosting) {
            (true, true) => tr!("together.guests_can_change_nothing_now"),
            (true, false) => tr!("together.the_board_is_frozen"),
            (false, _) => tr!("together.the_board_is_no_longer_frozen"),
        })
    } else if had.rules.private != private {
        Some(match private {
            true => tr!("together.new_notes_are_private_now"),
            false => tr!("together.all_notes_are_revealed"),
        })
    } else if had.rules.keeps != keeps && !hosting {
        Some(match keeps {
            true => tr!("together.you_keep_a_copy"),
            false => tr!("together.no_copy_stays_with_you"),
        })
    } else {
        None
    };
    if frozen && !had.frozen && !hosting {
        // What was on its way is not lost: Redo has it.
        c.finish_work();
    }
    if let Some(words) = words {
        c.say(words);
    }
    restrain(c, withheld, tx);
}

/// Stops what may no longer take the board out of Mugen, and says so.
fn restrain(c: &mut Canvas, before: bool, tx: &mut Tx) {
    let now = withheld(c);
    if now && c.export.is_some() {
        export::close(c, tx);
    }
    if now != before {
        c.say(match now {
            true => tr!("together.the_host_does_not_allow_copies"),
            false => tr!("together.you_can_export_and_copy_now"),
        });
    }
}

/// The host can be reached, so the board goes to whoever comes.
fn offer(c: &mut Canvas, tx: &mut Tx) {
    c.unguard(&HashMap::new());
    let large = c.pages().iter().find(|page| {
        let all = page.objects.iter();
        all.into_iter().any(|object| !wire::sound(object))
    });
    let fits = c.doc(None).fits();
    let trouble = match large {
        Some(page) => tr!(
            "together.name_has_something_on_it_that_is",
            name = page.name
        ),
        None if !fits => tr!("together.this_board_has_too_much_on_it").into(),
        None => {
            c.share();
            let doc = c.doc(None);
            if let Some(session) = &mut c.session {
                session.mirror = Some(Mirror::new(doc.clone()));
                session.ask(Ask::Doc(doc));
            }
            if c.together.is_some() {
                tx.focus_when_shown(window::COPY, tx.focus_visible());
            }
            return;
        }
    };
    leave(c);
    window::trouble(c, trouble, tx);
}

/// The host's board is here. What was open before is saved by now, or not wanted.
fn arrive(c: &mut Canvas, you: u64, doc: Doc, tx: &mut Tx) {
    // Something may have been dropped on the board meanwhile, which nobody has agreed to lose.
    let given_up = c.session.as_ref().map(|session| session.given_up);
    if given_up != Some(c.stamp().0) || c.unfinished() || c.file.asks() {
        leave(c);
        let words = tr!("together.your_board_changed_while_you_were_connecting");
        return window::trouble(c, words.into(), tx);
    }
    // Another board ends a session, but not the one it comes with.
    let Some(mut session) = c.session.take() else {
        return;
    };
    let board = c.joined(&doc);
    file::receive(c, board);
    c.share();
    session.you = you;
    session.mirror = Some(Mirror::new(doc));
    c.session = Some(session);
    window::close(c, tx);
}

/// Others came or went, or may do something else now.
fn meet(c: &mut Canvas, people: Vec<Person>, tx: &mut Tx) {
    let withheld = withheld(c);
    let Some(session) = &mut c.session else {
        return;
    };
    let had = session.level();
    let before = std::mem::replace(&mut session.people, people);
    let (you, now) = (session.you, session.level());
    let there = |all: &[Person], id: u64| all.iter().any(|person| person.id == id);
    let came = session.people.iter().find(|p| !there(&before, p.id));
    let went = before.iter().find(|p| !there(&session.people, p.id));
    let host = session.people.iter().find(|p| p.id == HOST);
    let words = if before.is_empty() {
        let host = host.filter(|_| you != HOST);
        host.map(|host| {
            let words = tr!("together.you_are_on_name_s_board_now", name = host.name);
            if session.state.rules.keeps {
                words
            } else {
                format!("{words}. {}", tr!("together.no_copy_stays_with_you"))
            }
        })
    } else if had != now {
        Some(match now {
            Level::Edit => tr!("together.you_can_edit_everything_now").into(),
            Level::Draw => tr!("together.you_can_draw_now_and_change_what").into(),
            Level::View => tr!("together.you_can_only_look_now").into(),
        })
    } else {
        came.map(|person| tr!("together.name_joined", name = person.name))
            .or_else(|| went.map(|person| tr!("together.name_left", name = person.name)))
    };
    let ids: HashSet<u64> = session.people.iter().map(|person| person.id).collect();
    session.others.keep(&ids);
    if had != now && now == Level::View {
        c.finish_work();
        c.set_tool(Tool::Hand);
    }
    if let Some(words) = words {
        c.say(words);
    }
    if !before.is_empty() {
        restrain(c, withheld, tx);
    }
}

fn end(c: &mut Canvas, over: Over, tx: &mut Tx) {
    let Some(session) = &c.session else {
        return;
    };
    let hosting = session.hosting;
    if !session.live() {
        c.session = None;
        window::trouble(c, over.words(hosting).into(), tx);
        return;
    }
    let left = conclude(c, tx);
    let title = match over {
        Over::Kicked => tr!("together.you_were_removed"),
        Over::Ended => tr!("together.the_session_is_over"),
        _ => tr!("together.the_connection_was_lost"),
    };
    let stays = match left {
        Left::Closed => tr!("together.the_board_was_closed_here"),
        _ if hosting => tr!("together.your_board_is_as_it_was"),
        _ => tr!("together.the_board_stays_open_here_as_a"),
    };
    let mut words = format!("{} {stays}", over.words(hosting));
    if left == Left::Part {
        words = format!("{words} {}", tr!("together.private_notes_did_not_come_along"));
    }
    window::close(c, tx);
    file::parted(c, title, words, tx);
}

impl Over {
    fn words(self, hosting: bool) -> &'static str {
        match self {
            Self::Left | Self::Ended => tr!("together.the_host_stopped_sharing_the_board"),
            Self::Kicked => tr!("together.the_host_removed_you_from_the_board"),
            Self::Refused => {
                tr!("together.this_session_is_over_or_its_code")
            }
            Self::Full => tr!("together.there_is_no_room_for_another_person"),
            Self::Version => tr!("together.the_host_has_another_version_of_mugen"),
            Self::Unreachable => {
                tr!("together.the_host_cannot_be_reached_the_session")
            }
            Self::Offline if hosting => {
                tr!("together.others_cannot_reach_you_check_your_internet")
            }
            Self::Offline => tr!("together.there_is_no_way_out_to_the"),
            Self::Lost => tr!("together.the_connection_broke_off"),
            Self::Broken => tr!("together.something_came_over_the_connection_that_makes"),
        }
    }
}

/// What the loader is to show, as long as nothing is shared yet.
pub fn waits(c: &Canvas) -> Vec<(String, Now)> {
    let waiting = c.session.as_ref().is_some_and(|session| !session.live());
    let wait = waiting.then(|| (WAIT.to_owned(), Now::default()));
    wait.into_iter().collect()
}
