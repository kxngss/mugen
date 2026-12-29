//! A shared board with people who are not there, for the clips in the settings. Nothing is connected:
//! the clip says what the others do, and the board hears of it as it would from a real host.

use super::net::{Link, News};
use super::room::{HOST, Mirror, cover};
use super::rules::State;
use super::shared_document::{Level, Op, Place};
use super::wire::{Live, Person, View};
use super::Session;
use crate::canvas::Canvas;
use crate::object::Object;
use std::sync::{Arc, mpsc};

/// Whoever shares the board, the one who looks at the clip, and a guest like them.
pub const ADA: u64 = HOST;
const YOU: u64 = HOST + 1;
pub const LIN: u64 = HOST + 2;

fn person(id: u64, name: &str) -> Person {
    Person {
        id,
        name: name.into(),
        hue: (id - HOST) as usize,
        level: Level::Edit,
    }
}

/// Makes the board one that Ada shares.
pub fn gather(c: &mut Canvas) {
    let (asks, _) = tokio::sync::mpsc::unbounded_channel();
    let (cast, news) = mpsc::channel();
    c.share();
    let mut session = Session::new(Link { asks, news }, false);
    session.mirror = Some(Mirror::new(c.doc(None)));
    session.you = YOU;
    session.people = vec![person(ADA, "Ada"), person(YOU, "Mugen")];
    session.cast = Some(cast);
    c.session = Some(session);
}

fn tell(c: &Canvas, news: News) {
    if let Some(cast) = c.session.as_ref().and_then(|session| session.cast.as_ref()) {
        // The session holds the other end too.
        let _ = cast.send(news);
    }
}

/// Lin comes along.
pub fn join(c: &Canvas) {
    let all = [(ADA, "Ada"), (YOU, "Mugen"), (LIN, "Lin")];
    tell(c, News::People(all.map(|(id, name)| person(id, name)).into()));
}

/// Somebody's pointer is at this place of the open page.
pub fn point(c: &Canvas, who: u64, at: [f64; 2]) {
    let live = Live {
        page: c.active_page_id() as u64,
        at: Some(at),
        ink: None,
        beam: None,
    };
    tell(c, News::Live(who, live));
}

fn put(c: &Canvas, drop: Vec<u64>, all: Vec<Arc<Object>>) {
    let page = c.active_page_id() as u64;
    let put = all.into_iter().map(|object| (object, Place::Top)).collect();
    tell(c, News::Ops(vec![Op::Objects { page, drop, put }]));
}

/// Somebody puts an object on the open page.
pub fn bring(c: &Canvas, who: u64, mut object: Object) {
    object.layer = c.stack().active;
    let names = vec![(ADA, "Ada".into()), (LIN, "Lin".into())];
    let of = vec![(object.id, who)];
    put(c, Vec::new(), vec![Arc::new(object)]);
    tell(c, News::Authors { names, of });
}

/// Hides all there is on the page as others' private notes are, until `reveal`.
pub fn hide(c: &Canvas) {
    let had = c.objects().iter().map(|object| object.id).collect();
    let covers = c.objects().iter().map(|o| Arc::new(cover(o, crate::object::fresh())));
    put(c, had, covers.collect());
}

/// Puts these in the place of all there is.
pub fn reveal(c: &Canvas, all: Vec<Object>) {
    let had = c.objects().iter().map(|object| object.id).collect();
    let layer = c.stack().active;
    let all = all.into_iter().map(|object| Arc::new(Object { layer, ..object }));
    put(c, had, all.collect());
}

/// Something else holds for everybody from now on.
pub fn settle(c: &Canvas, change: impl FnOnce(&mut State)) {
    if let Some(session) = &c.session {
        let mut state = session.state.clone();
        change(&mut state);
        tell(c, News::State(state));
    }
}

/// Ada looks at this part of the open page.
pub fn look(c: &Canvas, area: [f64; 4]) {
    let page = c.active_page_id() as u64;
    tell(c, News::View(View { page, area, all: false }));
}

/// Whether a click is a vote, and whether it shows who made what.
pub fn choose(c: &mut Canvas, votes: bool, labels: bool) {
    if let Some(session) = &mut c.session {
        (session.votes, session.labels) = (votes, labels);
    }
}
