//! The host's side of the connection: the people at the door and on the board, and passing on what
//! each may see.

use super::AT_DOOR;
use super::Ask;
use super::FROM_JOINER;
use super::GREET;
use super::LAST;
use super::LIVE_WAITING;
use super::LOOK;
use super::News;
use super::Over;
use super::Tell;
use super::WAITING;
use super::Whence;
use super::close;
use super::code;
use super::endpoint;
use super::frame;
use super::join_code::{Code, same, secret};
use super::note;
use super::write;
use crate::together::room::{HOST, Room};
use crate::together::rules::{Act, Floor, Lead, Rules};
use crate::together::shared_document::{Doc, Level, Op, split};
use crate::together::wire::{
    self, Hello, Live, MOST_HELLO, MOST_LIVE, Malformed, Note, Person, Table, Tables, VERSION, View,
};
use crate::together::{HUES, MOST_PEOPLE};
use iroh::endpoint::{Connection, ConnectionError, RecvStream, SendStream};
use iroh::{Endpoint, TransportAddr};
use std::collections::BTreeMap;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::timeout;

/// Something that happens to whoever shares the board.
enum Event {
    Knock(Hello, Connection, SendStream, RecvStream),
    Said(u64, Note),
    Gone(u64),
}

/// Somebody who joined, as the one who shares the board knows them.
struct Member {
    person: Person,
    connection: Connection,
    masked: bool,
    /// Where they say they are, for as long as only the relay is heard from.
    address: Option<IpAddr>,
    notes: mpsc::Sender<Note>,
    live: mpsc::Sender<Note>,
    writer: JoinHandle<()>,
}

struct Hub {
    room: Room,
    floor: Floor,
    /// Where the host looks, while the others may follow.
    view: Option<View>,
    /// What everybody who ever came is called.
    names: Vec<(u64, String)>,
    code: Code,
    host: Person,
    members: BTreeMap<u64, Member>,
    next: u64,
    whence: Vec<(u64, Whence)>,
    events: mpsc::Sender<Event>,
    tell: Tell,
}

pub(super) async fn run_host(
    name: String,
    masked: bool,
    mut asks: mpsc::UnboundedReceiver<Ask>,
    tell: Tell,
) -> (Over, Option<Endpoint>) {
    let endpoint = tokio::select! {
        endpoint = endpoint(masked) => endpoint,
        () = left(&mut asks) => return (Over::Left, None),
    };
    let Some(endpoint) = endpoint else {
        return (Over::Offline, None);
    };
    let code = Code {
        host: endpoint.id(),
        secret: secret(),
    };
    tell.send(News::Code(code.words()));
    let doc = loop {
        match asks.recv().await {
            None | Some(Ask::Leave) => return (Over::Left, Some(endpoint)),
            Some(Ask::Doc(doc)) => break doc,
            Some(_) => {}
        }
    };
    let (events, mut happens) = mpsc::channel(256);
    let door = tokio::spawn(door(endpoint.clone(), events.clone()));
    let name = if name.is_empty() { "Host".into() } else { name };
    let mut hub = Hub {
        room: Room::new(doc),
        floor: Floor::default(),
        view: None,
        names: vec![(HOST, name.clone())],
        code,
        host: Person {
            id: HOST,
            name,
            hue: 0,
            level: Level::Edit,
        },
        members: BTreeMap::new(),
        next: HOST + 1,
        whence: Vec::new(),
        events,
        tell,
    };
    hub.people();
    let (names, of) = (hub.names.clone(), hub.room.authors());
    hub.tell.send(News::Authors { names, of });
    let mut look = tokio::time::interval(LOOK);
    loop {
        tokio::select! {
            // A board that is gone leaves too.
            ask = asks.recv() => match ask {
                None | Some(Ask::Leave) => break,
                Some(ask) => hub.ask(ask),
            },
            Some(event) = happens.recv() => hub.happen(event),
            _ = look.tick() => hub.look(),
        }
    }
    door.abort();
    let mut ends = tokio::task::JoinSet::new();
    for (_, member) in std::mem::take(&mut hub.members) {
        let Member {
            notes,
            live,
            mut writer,
            connection,
            ..
        } = member;
        drop((notes, live));
        // The last changes go first.
        ends.spawn(async move {
            let _ = timeout(LAST, &mut writer).await;
            close(&connection, code::ENDED);
        });
    }
    ends.join_all().await;
    (Over::Left, Some(endpoint))
}

/// Waits until whoever is at the board gives up on what has not begun.
pub(super) async fn left(asks: &mut mpsc::UnboundedReceiver<Ask>) {
    while !matches!(asks.recv().await, None | Some(Ask::Leave)) {}
}

/// Hears who wants in. Until they have said something that makes sense, that is all they get.
async fn door(endpoint: Endpoint, events: mpsc::Sender<Event>) {
    let free = Arc::new(tokio::sync::Semaphore::new(AT_DOOR));
    while let Some(incoming) = endpoint.accept().await {
        let Ok(place) = free.clone().try_acquire_owned() else {
            incoming.refuse();
            continue;
        };
        let events = events.clone();
        tokio::spawn(async move {
            let _place = place;
            let greet = async {
                let connection = incoming.await.ok()?;
                let (send, mut recv) = connection.accept_bi().await.ok()?;
                let said = frame(&mut recv, MOST_HELLO).await?;
                let hello = said.and_then(|(kind, bytes)| match kind {
                    wire::NOTE => Hello::read(&bytes),
                    _ => Err(Malformed),
                });
                match hello {
                    Ok(hello) => Some(Event::Knock(hello, connection, send, recv)),
                    Err(Malformed) => {
                        close(&connection, code::MALFORMED);
                        None
                    }
                }
            };
            if let Ok(Some(knock)) = timeout(GREET, greet).await {
                let _ = events.send(knock).await;
            }
        });
    }
}

/// How many objects one note says the authors of.
const AUTHORS: usize = 20_000;

/// What the others may see of somebody's pointer and ink. The laser always shows.
pub(super) fn allowed(mut live: Live, rules: &Rules, draws: bool) -> Live {
    if rules.private || !draws {
        live.ink = None;
    }
    // Where somebody is would tell whose the notes there are.
    if (rules.private || rules.no_cursors) && live.beam.is_none() {
        live.at = None;
        if live.ink.is_none() {
            live.page = 0;
        }
    }
    live
}

impl Hub {
    fn ask(&mut self, ask: Ask) {
        match ask {
            Ask::Ops { count, ops } => {
                self.change(HOST, count, ops, false);
            }
            Ask::Live(live) => self.show(HOST, allowed(live, &self.floor.rules, true)),
            Ask::Rules(rules) => self.set(rules),
            Ask::Act(act) => self.act(HOST, act),
            Ask::View(view) => {
                let leads = self.floor.rules.lead != Lead::Off;
                if leads {
                    self.view = Some(View { all: false, ..view });
                }
                if leads || view.all {
                    for who in self.others(HOST) {
                        self.send(who, Note::View(view));
                    }
                }
            }
            Ask::Level(who, level) => {
                for (id, member) in &mut self.members {
                    if who.is_none_or(|who| who == *id) {
                        member.person.level = level;
                    }
                }
                self.people();
            }
            Ask::Kick(who) => {
                if self.let_go(who, code::KICKED) {
                    // Nobody can tell two people with one code apart, so it is good for no one now.
                    self.code.secret = secret();
                    self.tell.send(News::Code(self.code.words()));
                }
            }
            Ask::Doc(_) | Ask::Leave => {}
        }
    }

    fn happen(&mut self, event: Event) {
        match event {
            Event::Knock(hello, connection, send, recv) => {
                let why_not = if hello.version != VERSION {
                    Some(code::VERSION)
                } else if !same(&hello.secret, &self.code.secret) {
                    Some(code::REFUSED)
                } else if self.members.len() + 1 >= MOST_PEOPLE {
                    Some(code::FULL)
                } else {
                    None
                };
                match why_not {
                    Some(why) => close(&connection, why),
                    None => self.let_in(hello, connection, send, recv),
                }
            }
            Event::Said(who, note) => {
                let Some(member) = self.members.get(&who) else {
                    return;
                };
                let level = member.person.level;
                match note {
                    Note::Ops { count, ops, odd } => self.change(who, count, ops, odd),
                    Note::Live { live, .. } => {
                        let draws = level != Level::View && !self.floor.frozen;
                        let live = allowed(live, &self.floor.rules, draws);
                        self.tell.send(News::Live(who, live.clone()));
                        self.show(who, live);
                    }
                    Note::Act(act) => self.act(who, act),
                    _ => {
                        self.let_go(who, code::MALFORMED);
                    }
                }
            }
            Event::Gone(who) => {
                self.let_go(who, code::MALFORMED);
            }
        }
    }

    /// Tells one person, whoever shares the board included, what they may know.
    fn state(&mut self, who: u64) {
        let state = self.floor.seen_by(who, Instant::now());
        if who == HOST {
            self.tell.send(News::State(state));
        } else {
            self.send(who, Note::State(state));
        }
    }

    fn states(&mut self) {
        self.state(HOST);
        for who in self.others(HOST) {
            self.state(who);
        }
    }

    fn act(&mut self, who: u64, act: Act) {
        let level = self.members.get(&who).map_or(Level::Edit, |m| m.person.level);
        let room = &self.room;
        let there = |object| room.open(object);
        let done = self.floor.act(who, level, act, there, Instant::now());
        self.room.frozen = self.floor.frozen;
        // The others are not told that somebody has voted.
        if done && !matches!(act, Act::Put(_) | Act::Take(_)) {
            self.states();
        } else {
            self.state(who);
        }
    }

    /// Makes the rules hold. Notes hidden so far show with the end of private mode.
    fn set(&mut self, rules: Rules) {
        if rules.lead == Lead::Off {
            self.view = None;
        }
        let shows = !rules.private && self.room.is_private();
        if rules.private {
            self.room.hide();
        }
        self.floor.rules = rules;
        if shows {
            for who in self.others(HOST) {
                for ops in split(self.room.reveal(who)) {
                    let (count, odd) = (0, false);
                    self.send(who, Note::Ops { count, ops, odd });
                }
            }
            self.tell.send(News::Ops(self.room.reveal(HOST)));
            let of = self.room.end();
            self.authors(&[], &of);
        }
        self.states();
    }

    /// Makes a change, answers it, and tells the others as much of it as they may know.
    fn change(&mut self, who: u64, count: u64, ops: Vec<Op>, odd: bool) {
        let level = self.members.get(&who).map_or(Level::Edit, |m| m.person.level);
        let ops = self.room.unmask(ops);
        let ids: Vec<u64> = (ops.iter())
            .flat_map(|op| match op {
                Op::Objects { drop, put, .. } => {
                    let put = put.iter().map(|(object, _)| object.id);
                    drop.iter().copied().chain(put).collect()
                }
                _ => Vec::new(),
            })
            .collect();
        let new: Vec<u64> = (ids.iter().copied())
            .filter(|id| self.room.author(*id).is_none())
            .collect();
        let kept = !odd && self.room.take(who, level, &ops);
        if who == HOST {
            self.tell.send(News::Ack { count, kept });
        } else {
            self.send(who, Note::Ack { count, kept });
        }
        if !kept {
            return;
        }
        if who != HOST {
            let behind = self.room.behind(ids);
            if !behind.is_empty() {
                self.tell.send(News::Hidden(behind));
            }
            self.tell.send(News::Ops(self.room.mask(&ops, HOST)));
        }
        for other in self.others(who) {
            let ops = self.room.mask(&ops, other);
            let (count, odd) = (0, false);
            self.send(other, Note::Ops { count, ops, odd });
        }
        let of = new.into_iter().filter_map(|id| Some((id, self.room.author(id)?)));
        let of: Vec<_> = of.collect();
        self.authors(&[], &of);
    }

    /// Tells everybody who made what, or what somebody new is called.
    fn authors(&mut self, names: &[(u64, String)], of: &[(u64, u64)]) {
        if names.is_empty() && of.is_empty() {
            return;
        }
        for who in self.others(HOST) {
            self.tell_authors(who, names, of);
        }
        let (names, of) = (names.to_vec(), of.to_vec());
        self.tell.send(News::Authors { names, of });
    }

    fn tell_authors(&mut self, who: u64, names: &[(u64, String)], of: &[(u64, u64)]) {
        let names = names.to_vec();
        let of_first = of.chunks(AUTHORS).next().unwrap_or_default().to_vec();
        self.send(who, Note::Authors { names, of: of_first });
        for of in of.chunks(AUTHORS).skip(1) {
            let (names, of) = (Vec::new(), of.to_vec());
            self.send(who, Note::Authors { names, of });
        }
    }

    fn let_in(&mut self, hello: Hello, connection: Connection, send: SendStream, recv: RecvStream) {
        let id = self.next;
        self.next += 1;
        let taken = |hue: &usize| self.members.values().all(|m| m.person.hue != *hue);
        let hue = (1..HUES).find(taken).unwrap_or_default();
        let tables = Table::new(FROM_JOINER);
        let (notes, to_write) = mpsc::channel(WAITING);
        let (live, live_to_write) = mpsc::channel(LIVE_WAITING);
        let writer = tokio::spawn(write(send, to_write, tables.clone()));
        tokio::spawn(hear(
            id,
            recv,
            connection.clone(),
            tables,
            self.events.clone(),
        ));
        let moving = connection.clone();
        let events = self.events.clone();
        tokio::spawn(async move {
            let Ok((send, recv)) = moving.accept_bi().await else {
                return;
            };
            let tables = Table::new(0);
            tokio::spawn(write(send, live_to_write, tables.clone()));
            hear_live(id, recv, moving, tables, events).await;
        });
        // Two with one name are told apart by a number.
        let taken = |name: &str| {
            let mut all = self.members.values().map(|member| &member.person);
            self.host.name == name || all.any(|person| person.name == name)
        };
        let numbered = (2..).map(|n| format!("{} {n}", hello.name));
        let mut names = std::iter::once(hello.name.clone()).chain(numbered);
        let name = names.find(|name| !taken(name)).unwrap_or_default();
        let person = Person {
            id,
            name,
            hue,
            level: Level::Edit,
        };
        self.names.push((id, person.name.clone()));
        self.authors(&[(id, person.name.clone())], &[]);
        self.members.insert(
            id,
            Member {
                person,
                connection,
                masked: hello.masked,
                address: hello.address,
                notes,
                live,
                writer,
            },
        );
        self.send(id, Note::Welcome { you: id });
        for ops in split(Doc::blank().delta(&self.room.seen_by(id))) {
            let odd = false;
            self.send(id, Note::Ops { count: 0, ops, odd });
        }
        self.state(id);
        let (names, of) = (self.names.clone(), self.room.authors());
        self.tell_authors(id, &names, &of);
        if let Some(view) = self.view {
            self.send(id, Note::View(view));
        }
        self.send(id, Note::Ready);
        self.people();
        self.look();
    }

    /// Ends somebody's part in it. False if they had none.
    fn let_go(&mut self, who: u64, why: u32) -> bool {
        let Some(member) = self.members.remove(&who) else {
            return false;
        };
        close(&member.connection, why);
        self.people();
        true
    }

    /// Tells one of them. Whoever cannot keep up is let go, as others would have to wait.
    fn send(&mut self, who: u64, note: Note) {
        let behind = (self.members.get(&who)).is_some_and(|m| m.notes.try_send(note).is_err());
        if behind {
            self.let_go(who, code::SLOW);
        }
    }

    fn others(&self, but: u64) -> Vec<u64> {
        self.members
            .keys()
            .copied()
            .filter(|id| *id != but)
            .collect()
    }

    /// Pointers and ink on its way. What somebody has no time for they never get.
    fn show(&self, who: u64, live: Live) {
        for (id, member) in &self.members {
            if *id != who {
                let live = live.clone();
                let _ = member.live.try_send(Note::Live { who, live });
            }
        }
    }

    fn people(&mut self) {
        let all = self.members.values().map(|member| member.person.clone());
        let all: Vec<Person> = std::iter::once(self.host.clone()).chain(all).collect();
        self.tell.send(News::People(all.clone()));
        for who in self.others(HOST) {
            if let Some(member) = self.members.get(&who) {
                let _ = member.notes.try_send(Note::People(all.clone()));
            }
        }
    }

    /// Looks up which way everybody comes now.
    fn look(&mut self) {
        let whence = self.members.iter().map(|(id, member)| {
            if member.masked {
                return (*id, Whence::Hidden);
            }
            let paths = member.connection.paths();
            let direct = |path: &TransportAddr| match path {
                TransportAddr::Ip(address) => Some(address.ip().to_canonical()),
                _ => None,
            };
            let mut found = None;
            for path in paths.iter() {
                if let Some(address) = direct(path.remote_addr())
                    && (found.is_none() || path.is_selected())
                {
                    found = Some(address);
                }
            }
            let address = found.or(member.address);
            (*id, address.map_or(Whence::Unknown, Whence::Address))
        });
        let whence: Vec<_> = whence.collect();
        if whence != self.whence {
            self.whence.clone_from(&whence);
            self.tell.send(News::Whence(whence));
        }
    }
}

/// Hears what somebody changes.
async fn hear(
    who: u64,
    mut from: RecvStream,
    connection: Connection,
    tables: Tables,
    events: mpsc::Sender<Event>,
) {
    while let Some(note) = note(&mut from, usize::MAX, &tables).await {
        let Ok(note) = note else {
            close(&connection, code::MALFORMED);
            break;
        };
        if events.send(Event::Said(who, note)).await.is_err() {
            break;
        }
        // Nobody works faster than this. Who sends more waits.
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    let _ = events.send(Event::Gone(who)).await;
}

/// Hears where somebody's pointer is.
async fn hear_live(
    who: u64,
    mut from: RecvStream,
    connection: Connection,
    tables: Tables,
    events: mpsc::Sender<Event>,
) {
    while let Some(note) = note(&mut from, MOST_LIVE, &tables).await {
        let Ok(note @ Note::Live { .. }) = note else {
            close(&connection, code::MALFORMED);
            break;
        };
        if events.send(Event::Said(who, note)).await.is_err() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// Why it is over, from how the connection ended.
pub(super) fn over(error: &ConnectionError) -> Over {
    let ConnectionError::ApplicationClosed(closed) = error else {
        return Over::Lost;
    };
    match u32::try_from(closed.error_code.into_inner()) {
        Ok(code::ENDED) => Over::Ended,
        Ok(code::KICKED) => Over::Kicked,
        Ok(code::REFUSED) => Over::Refused,
        Ok(code::FULL) => Over::Full,
        Ok(code::VERSION) => Over::Version,
        Ok(code::MALFORMED) => Over::Broken,
        _ => Over::Lost,
    }
}

/// The first address that others on the internet could know this computer by.
pub(super) fn public(endpoint: &Endpoint) -> Option<IpAddr> {
    let address = endpoint.addr();
    let mut all = address.ip_addrs().map(|a| a.ip().to_canonical());
    all.find(|ip| crate::together::country::is_public(*ip))
}
