//! The connection. iroh finds the way between two computers behind their routers and encrypts
//! what goes over it. Where they cannot reach each other, a relay passes it on, which cannot read
//! it. All of this is on a thread of its own that is only there while a board is shared.

mod host_hub;
pub(super) mod join_code;
mod joiner;

use super::rules::{Act, Rules, State};
use super::shared_document::{Doc, Level, Op};
use super::wire::{self, Live, Malformed, Note, Person, Tables, View};
use crate::canvas::WAKE;
use crate::object::Object;
use host_hub::run_host;
use iroh::endpoint::{Connection, PortmapperConfig, RecvStream, SendStream, VarInt, presets};
use iroh::{Endpoint, RelayMode, SecretKey};
use join_code::Code;
use joiner::run_join;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, PoisonError, mpsc as std_mpsc};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tokio::time::timeout;

const ALPN: &[u8] = b"mugen/together/1";

/// How long to wait for a relay, for the other computer, and for what somebody new has to say.
const ONLINE: Duration = Duration::from_secs(12);
const REACH: Duration = Duration::from_secs(20);
const GREET: Duration = Duration::from_secs(10);
/// How long the last changes may take on the way out.
const LAST: Duration = Duration::from_secs(1);
/// How often it is looked up what way people come.
const LOOK: Duration = Duration::from_secs(2);
/// How many may be at the door without having shown the code.
const AT_DOOR: usize = 32;
/// Notes that may wait for somebody slow, before they are let go.
const WAITING: usize = 20_000;
const LIVE_WAITING: usize = 64;
/// Bytes of ink and pictures, as they are in memory, that are taken from one joiner, and from
/// whoever shares the board.
const FROM_JOINER: usize = 1 << 30;
const FROM_HOST: usize = 8 << 30;

/// Why a connection was closed, as the other side is told.
mod code {
    pub const ENDED: u32 = 1;
    pub const KICKED: u32 = 2;
    pub const REFUSED: u32 = 3;
    pub const FULL: u32 = 4;
    pub const VERSION: u32 = 5;
    pub const MALFORMED: u32 = 6;
    pub const LEFT: u32 = 7;
    pub const SLOW: u32 = 8;
}

/// What the board asks of the connection.
pub enum Ask {
    /// Lets others in, who get this.
    Doc(Doc),
    Ops {
        count: u64,
        ops: Vec<Op>,
    },
    Live(Live),
    /// What somebody may do, or everybody.
    Level(Option<u64>, Level),
    Kick(u64),
    /// What holds for everybody from now on.
    Rules(Rules),
    Act(Act),
    /// Where the one who shares the board looks.
    View(View),
    Leave,
}

/// Where somebody comes from, for the one who shares the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whence {
    Unknown,
    Hidden,
    Address(IpAddr),
}

/// What the connection tells the board.
pub enum News {
    /// Others can come, with this code.
    Code(String),
    /// The other side answered, and the board is on its way.
    Reached,
    /// The board is here.
    Start {
        you: u64,
        doc: Doc,
    },
    Ops(Vec<Op>),
    Ack {
        count: u64,
        kept: bool,
    },
    People(Vec<Person>),
    Whence(Vec<(u64, Whence)>),
    Live(u64, Live),
    State(State),
    Authors {
        names: Vec<(u64, String)>,
        of: Vec<(u64, u64)>,
    },
    View(View),
    /// The hidden notes behind what stands in for them, or that they are gone, for the one who
    /// shares the board. Only so that saving it loses nothing: they are not to be shown.
    Hidden(Vec<(u64, Option<Arc<Object>>)>),
    Over(Over),
}

/// How it ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    /// By whoever is at this computer.
    Left,
    /// By whoever shares the board.
    Ended,
    Kicked,
    /// The code is not or no longer good.
    Refused,
    Full,
    Version,
    /// Nobody answered.
    Unreachable,
    /// There is no way out to the internet.
    Offline,
    /// The connection broke off.
    Lost,
    /// What came made no sense.
    Broken,
}

/// The board's end of it.
pub struct Link {
    pub asks: mpsc::UnboundedSender<Ask>,
    pub news: std_mpsc::Receiver<News>,
}

/// The connections there are, each with what hangs up once it is closed.
type Running = Vec<(mpsc::UnboundedSender<Ask>, std_mpsc::Receiver<()>)>;
static RUNNING: Mutex<Running> = Mutex::new(Vec::new());

/// The app is about to be gone: says goodbye to the others, while `last` runs.
pub fn finish(last: fn()) {
    let running = std::mem::take(&mut *RUNNING.lock().unwrap_or_else(PoisonError::into_inner));
    for (asks, _) in &running {
        let _ = asks.send(Ask::Leave);
    }
    last();
    let until = Instant::now() + 2 * LAST;
    for (_, done) in running {
        let _ = done.recv_timeout(until.saturating_duration_since(Instant::now()));
    }
}

#[derive(Clone)]
struct Tell(std_mpsc::Sender<News>);

impl Tell {
    fn send(&self, news: News) {
        // A board that is gone needs no news.
        if self.0.send(news).is_ok()
            && let Some(wake) = WAKE.get()
        {
            wake();
        }
    }
}

pub fn host(name: String, masked: bool) -> Link {
    start(move |asks, tell| run_host(name, masked, asks, tell))
}

pub fn join(code: Code, name: String, masked: bool) -> Link {
    start(move |asks, tell| run_join(code, name, masked, asks, tell))
}

fn start<F: Future<Output = (Over, Option<Endpoint>)>>(
    work: impl FnOnce(mpsc::UnboundedReceiver<Ask>, Tell) -> F + Send + 'static,
) -> Link {
    let (asks, asked) = mpsc::unbounded_channel();
    let (tell, news) = std_mpsc::channel();
    let (end, done) = std_mpsc::channel::<()>();
    let tell = Tell(tell);
    let broken = tell.clone();
    let thread = std::thread::Builder::new().name("together".into());
    let started = thread.spawn(move || {
        let _end = end;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("together")
            .enable_all()
            .build();
        let Ok(runtime) = runtime else {
            return tell.send(News::Over(Over::Broken));
        };
        runtime.block_on(async {
            let (over, endpoint) = work(asked, tell.clone()).await;
            tell.send(News::Over(over));
            if let Some(endpoint) = endpoint {
                // So the others hear of it.
                let _ = timeout(Duration::from_secs(3), endpoint.close()).await;
            }
        });
        runtime.shutdown_timeout(Duration::from_millis(200));
    });
    if started.is_err() {
        broken.send(News::Over(Over::Broken));
    }
    let mut running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
    running.retain(|(_, done)| done.try_recv() == Err(std_mpsc::TryRecvError::Empty));
    running.push((asks.clone(), done));
    Link { asks, news }
}

/// This computer's end of all connections. A masked one has no sockets of its own to be reached
/// through and asks nobody for its address, so the relay is all the other side ever hears from.
async fn endpoint(masked: bool) -> Option<Endpoint> {
    // Its key is made up each time and known to no directory, so it says nothing about anybody.
    let builder = Endpoint::builder(presets::Minimal)
        .relay_mode(RelayMode::Default)
        .secret_key(SecretKey::generate())
        .alpns(vec![ALPN.to_vec()]);
    let builder = if masked {
        builder
            .clear_ip_transports()
            .portmapper_config(PortmapperConfig::Disabled)
    } else {
        builder
    };
    let endpoint = builder.bind().await.ok()?;
    if timeout(ONLINE, endpoint.online()).await.is_err() {
        endpoint.close().await;
        return None;
    }
    Some(endpoint)
}

/// Reads one frame. Room for it is only made as it comes in.
async fn frame(from: &mut RecvStream, most: usize) -> Option<Result<(u8, Vec<u8>), Malformed>> {
    const PART: usize = 64 << 10;
    let mut head = [0; 5];
    from.read_exact(&mut head).await.ok()?;
    let (kind, length) = match wire::begin(head, most) {
        Ok(begun) => begun,
        Err(malformed) => return Some(Err(malformed)),
    };
    let mut bytes = Vec::new();
    while bytes.len() < length {
        let at = bytes.len();
        bytes.resize(length.min(at + PART), 0);
        from.read_exact(&mut bytes[at..]).await.ok()?;
    }
    Some(Ok((kind, bytes)))
}

/// Reads until something is said. `None` once there will be nothing more.
async fn note(
    from: &mut RecvStream,
    most: usize,
    tables: &Tables,
) -> Option<Result<Note, Malformed>> {
    loop {
        let (kind, bytes) = match frame(from, most).await? {
            Ok(frame) => frame,
            Err(malformed) => return Some(Err(malformed)),
        };
        let tables = tables.clone();
        // Away from the connection: it may take long, and what breaks there breaks alone.
        let read = tokio::task::spawn_blocking(move || wire::unpack(kind, bytes, &tables));
        match read.await.unwrap_or(Err(Malformed)) {
            Ok(None) => {}
            Ok(Some(note)) => return Some(Ok(note)),
            Err(malformed) => return Some(Err(malformed)),
        }
    }
}

/// Sends notes as long as there are any to come, and sees the last of them arrive.
async fn write(mut to: SendStream, mut notes: mpsc::Receiver<Note>, tables: Tables) {
    while let Some(note) = notes.recv().await {
        let Ok(bytes) = wire::pack(&note, &tables) else {
            break;
        };
        if to.write_all(&bytes).await.is_err() {
            return;
        }
    }
    let _ = to.finish();
    let _ = timeout(LAST, to.stopped()).await;
}

fn close(connection: &Connection, why: u32) {
    connection.close(VarInt::from_u32(why), b"");
}

#[cfg(test)]
mod tests {
    use super::host_hub::allowed;
    use super::join_code::{Code, MARK, secret};
    use super::*;

    #[test]
    fn pointers_and_ink_show_only_what_they_may() {
        let live = |beam: bool| Live {
            page: 7,
            at: Some([1.0; 2]),
            ink: Some(wire::Ink {
                id: 1,
                head: Vec::new(),
                look: None,
                from: 0,
                samples: Vec::new(),
            }),
            beam: beam.then(|| crate::tools::laser::Beam {
                held: 0,
                wiped: false,
                look: Default::default(),
                pieces: Vec::new(),
            }),
        };
        let shown = |beam, private, no_cursors, draws| {
            let rules = Rules {
                private,
                no_cursors,
                ..Rules::default()
            };
            let live = allowed(live(beam), &rules, draws);
            (live.page, live.at.is_some(), live.ink.is_some())
        };
        assert_eq!(shown(false, false, false, true), (7, true, true));
        // Frozen, or with leave to look only.
        assert_eq!(shown(false, false, false, false), (7, true, false));
        assert_eq!(shown(false, false, true, true), (7, false, true));
        assert_eq!(shown(false, true, false, true), (0, false, false));
        assert_eq!(shown(true, true, true, true), (7, true, false));
    }

    #[test]
    fn a_code_is_whole_or_no_code() {
        let code = Code {
            host: SecretKey::generate().public(),
            secret: secret(),
        };
        let words = code.words();
        assert_eq!(Code::read(&words), Some(code.clone()));
        let broken = format!("  {}\n{} ", &words[..20], &words[20..]);
        assert_eq!(Code::read(&broken), Some(code));
        for i in MARK.len()..words.len() {
            let mut other = words.clone().into_bytes();
            other[i] = if other[i] == b'A' { b'B' } else { b'A' };
            assert_eq!(Code::read(&String::from_utf8(other).unwrap()), None, "{i}");
        }
        for wrong in [
            "",
            "mugen-",
            "mugen-AAAA",
            "hello",
            &words[..words.len() - 1],
        ] {
            assert_eq!(Code::read(wrong), None, "{wrong}");
        }
    }

    /// One end of a real connection, which says whatever it likes and hears what comes.
    struct End {
        link: Link,
        mirror: Option<super::super::room::Mirror>,
        state: State,
        authors: Vec<(u64, u64)>,
        view: Option<View>,
        ink: bool,
        kept: Option<bool>,
        over: Option<Over>,
    }

    impl End {
        fn new(link: Link) -> Self {
            Self {
                link,
                mirror: None,
                state: State::default(),
                authors: Vec::new(),
                view: None,
                ink: false,
                kept: None,
                over: None,
            }
        }

        fn ask(&self, ask: Ask) {
            self.link.asks.send(ask).ok().unwrap();
        }

        /// Hears what comes until something holds.
        fn until(&mut self, what: &str, holds: impl Fn(&Self) -> bool) {
            let end = Instant::now() + Duration::from_secs(30);
            while !holds(self) {
                let left = end.saturating_duration_since(Instant::now());
                match self.link.news.recv_timeout(left).unwrap_or_else(|_| panic!("{what}")) {
                    News::Start { doc, .. } => {
                        self.mirror = Some(super::super::room::Mirror::new(doc));
                    }
                    News::Ops(ops) => self.mirror.as_mut().unwrap().hear(&ops),
                    News::Ack { count, kept } => {
                        self.mirror.as_mut().unwrap().answer(count, kept);
                        self.kept = Some(kept);
                    }
                    News::State(state) => self.state = state,
                    News::Authors { of, .. } => self.authors.extend(of),
                    News::View(view) => self.view = Some(view),
                    News::Live(_, live) => self.ink |= live.ink.is_some(),
                    News::Over(over) => self.over = Some(over),
                    _ => {}
                }
            }
        }

        /// Makes a change without asking whether it may, and returns whether it was taken.
        fn make(&mut self, ops: Vec<Op>) -> bool {
            let count = self.mirror.as_mut().unwrap().make(ops.clone());
            self.kept = None;
            self.ask(Ask::Ops { count, ops });
            self.until("an answer", |end| end.kept.is_some());
            self.kept.unwrap()
        }

        fn objects(&self) -> Vec<Arc<Object>> {
            self.mirror.as_ref().unwrap().shown().pages[0].objects.clone()
        }
    }

    #[test]
    #[ignore = "goes over the internet"]
    fn the_host_keeps_the_rules_over_a_real_connection() {
        use crate::together::shared_document::{Place, Sheet};
        use super::super::rules::Who;
        use crate::object::{Guard, fresh};

        let layer = crate::pages::layers::Layer::new("Layer 1".into());
        let dot = |at: f64| {
            let mut stroke = crate::object::ink::Stroke::new([at, at], None, 1.0, 0.0);
            stroke.extend([at + 40.0, at + 9.0], None, 1.0);
            Arc::new(Object { layer: layer.id, ..Object::ink(stroke) })
        };
        let put = |object: Arc<Object>, place| {
            let (page, drop) = (1, Vec::new());
            vec![Op::Objects { page, drop, put: vec![(object, place)] }]
        };
        let gone = |id| vec![Op::Objects { page: 1, drop: vec![id], put: Vec::new() }];
        let old = dot(0.0);
        let doc = Doc {
            pages: vec![Arc::new(Sheet {
                id: 1,
                version: fresh(),
                name: "Page 1".into(),
                paper: Default::default(),
                tint: Default::default(),
                talk: Default::default(),
                layers: vec![layer.clone()],
                objects: vec![old.clone()],
            })],
            template: Default::default(),
        };

        let link = host("Ada".into(), false);
        let code = loop {
            match link.news.recv_timeout(Duration::from_secs(60)).expect("a code") {
                News::Code(code) => break Code::read(&code).unwrap(),
                News::Over(over) => panic!("{over:?}"),
                _ => {}
            }
        };
        let mut ada = End::new(link);
        ada.mirror = Some(super::super::room::Mirror::new(doc.clone()));
        ada.ask(Ask::Doc(doc));
        let come = |name: &str| {
            let mut end = End::new(join(code.clone(), name.into(), false));
            end.until("the board", |end| end.mirror.is_some() || end.over.is_some());
            assert_eq!(end.over, None);
            end
        };
        let (mut bo, mut cy) = (come("Bo"), come("Cy"));

        // Locked for guests, also while it is deleted.
        let locked = old.with(|o| (o.locked, o.guard) = (true, Guard::Host));
        assert!(ada.make(put(locked.clone(), Place::Keep)));
        bo.until("the lock", |bo| bo.objects()[0].guard == Guard::Host);
        assert!(!bo.make(gone(old.id)) && !bo.make(put(old.clone(), Place::Keep)));
        assert!(ada.make(gone(old.id)));
        assert!(!bo.make(put(old.clone(), Place::Top)));
        assert!(ada.make(put(locked, Place::Top)));

        // Frozen, and only by who may.
        bo.ask(Ask::Act(Act::Freeze(true)));
        ada.ask(Ask::Act(Act::Freeze(true)));
        bo.until("the freeze", |bo| bo.state.frozen);
        assert!(!bo.make(put(dot(100.0), Place::Top)));
        ada.ask(Ask::Act(Act::Freeze(false)));
        bo.until("the thaw", |bo| !bo.state.frozen);

        // Private notes: nobody else gets more than a cover, whoever comes late included.
        let rules = Rules { private: true, votes: Who::Editors, keeps: false, ..Rules::default() };
        ada.ask(Ask::Rules(rules.clone()));
        bo.until("private mode", |bo| bo.state.rules.private);
        let note = dot(200.0);
        assert!(bo.make(put(note.clone(), Place::Top)));
        let mut dee = come("Dee");
        assert!(dee.state.rules == rules, "known before the board is there");
        for end in [&mut ada, &mut cy, &mut dee] {
            end.until("the cover", |end| end.objects().len() == 2);
            let cover = end.objects()[1].clone();
            assert!(cover.guard == Guard::Cover && cover.id != note.id);
            assert!(!end.make(gone(cover.id)) && !end.make(gone(note.id)));
            assert!(end.authors.iter().all(|(object, _)| *object != note.id));
        }
        assert_eq!(bo.objects()[1].guard, Guard::None);
        ada.ask(Ask::Rules(Rules { private: false, ..rules }));
        for end in [&mut ada, &mut cy, &mut dee] {
            end.until("the note", |end| end.authors.contains(&(note.id, 1)));
            let all = end.objects();
            assert!(all.len() == 2 && all[1].id == note.id && all[1].guard == Guard::None);
        }

        // An anonymous vote, which somebody leaves in between.
        bo.ask(Ask::Act(Act::Open { each: 1, named: false }));
        for end in [&mut bo, &mut cy, &mut dee] {
            end.until("the vote", |end| end.state.vote.is_some());
            end.ask(Ask::Act(Act::Put(note.id)));
            end.ask(Ask::Act(Act::Put(note.id)));
            end.until("one's own vote", |end| {
                end.state.vote.as_ref().is_some_and(|vote| !vote.mine.is_empty())
            });
            let vote = end.state.vote.as_ref().unwrap();
            assert!(vote.results.is_empty() && vote.mine == [(note.id, 1)]);
        }
        dee.ask(Ask::Leave);
        dee.until("the end", |dee| dee.over.is_some());
        bo.ask(Ask::Act(Act::Close));
        cy.until("the result", |cy| cy.state.vote.as_ref().is_some_and(|vote| !vote.open));
        let results = &cy.state.vote.as_ref().unwrap().results;
        assert!(results.len() == 1 && results[0].count == 3 && results[0].voters.is_empty());

        // The time that is left, for whoever comes later, and the way to the host.
        ada.ask(Ask::Act(Act::Start(60_000)));
        cy.until("the timer", |cy| cy.state.timer.is_some());
        std::thread::sleep(Duration::from_secs(2));
        let eve = come("Eve");
        let timer = eve.state.timer.unwrap();
        assert!(timer.running && (40_000..=58_000).contains(&timer.left), "{timer:?}");
        ada.ask(Ask::View(View { page: 1, area: [0.0, 0.0, 800.0, 600.0], all: true }));
        cy.until("the call", |cy| cy.view.is_some_and(|view| view.all));

        ada.ask(Ask::Leave);
        for end in [&mut bo, &mut cy] {
            end.until("the end", |end| end.over.is_some());
            assert_eq!(end.over, Some(Over::Ended));
        }
    }
}
