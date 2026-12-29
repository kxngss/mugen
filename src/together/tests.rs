//! What a session does to the board here, without a connection: what would come over one is told.

use super::net::{Ask, News};
use super::rules::{Act, Lead, Rules, State, Takes, Tally, Timer, Vote};
use super::wire::{Person, View};
use super::*;
use crate::canvas::frame_loop::poll as frame;
use crate::canvas::window_view::view;
use crate::commands::shortcuts;
use crate::object::ink::Stroke;
use crate::object::{Guard, fresh};
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use std::sync::mpsc::Sender;
use tokio::sync::mpsc::UnboundedReceiver;

struct Place {
    app: Runtime<Canvas>,
    news: Sender<News>,
    asks: UnboundedReceiver<Ask>,
}

fn stroke(x: f64) -> Stroke {
    let mut stroke = Stroke::new([x, 0.0], Some(0.4), 3.0, 0.1);
    stroke.extend([x + 100.0, 60.0], Some(0.7), 1.0);
    stroke
}

impl Place {
    /// At a board with one stroke on it, as the host or as a guest.
    fn new(hosting: bool) -> Self {
        let env = Env::new(true, 1.0);
        let mut app = Runtime::new(Canvas::default(), view, (1200.0, 800.0), env);
        app.poll = Some(frame);
        app.hooks.on_key_capture = Some(shortcuts::press);
        app.frame(0.0);
        app.state.keep(stroke(0.0), fresh());
        let (tell, news) = std::sync::mpsc::channel();
        let (send, asks) = tokio::sync::mpsc::unbounded_channel();
        let mut session = Session::new(net::Link { asks: send, news }, hosting);
        app.state.share();
        let doc = app.state.doc(None);
        session.mirror = Some(Mirror::new(doc));
        session.you = if hosting { HOST } else { 1 };
        app.state.session = Some(session);
        let mut place = Self { app, news: tell, asks };
        let person = |id, name: &str| Person {
            id,
            name: name.into(),
            hue: id as usize,
            level: Level::Edit,
        };
        place.hear(News::People(vec![person(HOST, "Ada"), person(1, "Bo")]));
        place
    }

    fn hear(&mut self, news: News) {
        self.news.send(news).unwrap();
        self.pass();
    }

    fn state(&mut self, change: impl FnOnce(&mut State)) {
        let mut state = self.app.state.session.as_ref().unwrap().state.clone();
        change(&mut state);
        self.hear(News::State(state));
    }

    fn pass(&mut self) {
        for _ in 0..20 {
            self.app.frame(0.05);
        }
    }

    /// The box of an element, if it is there.
    fn find(&self, key: &str) -> Option<[f32; 4]> {
        let all = self.app.elements();
        let found = all.iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting);
        found.map(|e| e.rect)
    }

    fn click(&mut self, [x, y]: [f32; 2]) {
        self.app.pointer_down(x, y);
        self.app.pointer_up(x, y);
        self.pass();
    }

    fn press(&mut self, key: &str) {
        let [x, y, w, h] = self.find(key).unwrap_or_else(|| panic!("missing {key}"));
        self.click([x + w / 2.0, y + h / 2.0]);
    }

    fn key(&mut self, letter: &str) {
        let (ctrl, cmd) = (true, true);
        let mods = Mods { ctrl, cmd, ..Mods::NONE };
        self.app.key(KeyEvent { key: Key::Text(letter.into()), mods });
        self.pass();
    }

    fn acts(&mut self) -> Vec<Act> {
        let mut all = Vec::new();
        while let Ok(ask) = self.asks.try_recv() {
            if let Ask::Act(act) = ask {
                all.push(act);
            }
        }
        all
    }
}

#[test]
fn what_is_drawn_on_a_frozen_board_waits_for_redo() {
    let mut bo = Place::new(false);
    bo.state(|state| state.frozen = true);
    bo.app.state.keep(stroke(300.0), fresh());
    bo.pass();
    assert_eq!(bo.app.state.objects().len(), 1);
    while let Ok(ask) = bo.asks.try_recv() {
        assert!(!matches!(ask, Ask::Ops { .. }));
    }
    bo.key("y");
    assert_eq!(bo.app.state.objects().len(), 1, "it is still frozen");
    bo.state(|state| state.frozen = false);
    bo.key("y");
    assert_eq!(bo.app.state.objects().len(), 2);
}

#[test]
fn a_change_the_host_got_too_late_waits_for_redo_as_well() {
    let mut bo = Place::new(false);
    bo.app.state.keep(stroke(300.0), fresh());
    bo.pass();
    let count = std::iter::from_fn(|| bo.asks.try_recv().ok()).find_map(|ask| match ask {
        Ask::Ops { count, .. } => Some(count),
        _ => None,
    });
    bo.state(|state| state.frozen = true);
    bo.hear(News::Ack { count: count.unwrap(), kept: false });
    assert_eq!(bo.app.state.objects().len(), 1);
    bo.state(|state| state.frozen = false);
    bo.key("y");
    assert_eq!(bo.app.state.objects().len(), 2);
}

#[test]
fn a_board_that_may_not_be_kept_is_not_to_be_saved_and_goes_in_the_end() {
    let mut bo = Place::new(false);
    bo.app.state.keep(stroke(300.0), fresh());
    assert!(file::unsaved(&bo.app.state));
    bo.state(|state| state.rules.keeps = false);
    assert!(!file::unsaved(&bo.app.state));
    bo.hear(News::Over(Over::Ended));
    assert!(bo.app.state.session.is_none());
    assert_eq!(bo.app.state.objects().len(), 0);

    // By default it stays, and is one's own to save.
    let mut bo = Place::new(false);
    bo.hear(News::Over(Over::Ended));
    assert_eq!(bo.app.state.objects().len(), 1);
    assert!(file::unsaved(&bo.app.state));
}

#[test]
fn nothing_is_copied_or_exported_where_the_host_says_no() {
    let mut bo = Place::new(false);
    bo.state(|state| state.rules.takes = Takes::Host);
    let c = &mut bo.app.state;
    let page = c.active_page_id();
    let ids: Vec<u64> = c.objects().iter().map(|o| o.id).collect();
    c.selection = ids.into_iter().collect();
    assert!(withheld(c));
    bo.key("c");
    assert!(bo.app.state.copied.0.is_empty());
    bo.app.update(|c, tx| crate::export::open(c, tx));
    assert!(bo.app.state.export.is_none());
    assert_eq!(bo.app.state.active_page_id(), page);
    // Whoever may edit is let out again.
    bo.state(|state| state.rules.takes = Takes::Editors);
    assert!(!withheld(&bo.app.state));
    bo.key("c");
    assert!(!bo.app.state.copied.0.is_empty());
}

#[test]
fn guests_go_where_the_host_looks() {
    let mut bo = Place::new(false);
    let page = bo.app.state.active_page_id() as u64;
    let far = View { page, area: [5000.0, 5000.0, 6000.0, 5600.0], all: false };
    let there = |bo: &Place| bo.app.state.world_view()[0] > 4000.0;
    let away = |bo: &mut Place| {
        let to = bo.app.state.aimed([-9000.0, -9000.0, -8000.0, -8400.0]);
        bo.app.state.go_to(to, false);
    };
    bo.hear(News::View(far));
    assert!(!there(&bo), "nobody leads");
    bo.state(|state| state.rules.lead = Lead::Offered);
    bo.hear(News::View(far));
    assert!(!there(&bo), "they have not chosen to");
    bo.press("together-follow");
    bo.pass();
    assert!(there(&bo));
    // Whoever goes elsewhere stops following, but not where it is forced.
    away(&mut bo);
    bo.pass();
    assert!(!there(&bo));
    bo.state(|state| state.rules.lead = Lead::Forced);
    bo.hear(News::View(far));
    away(&mut bo);
    bo.pass();
    assert!(there(&bo));
    // Called over once, they are free afterwards.
    bo.state(|state| state.rules.lead = Lead::Off);
    bo.hear(News::View(View { page, area: [0.0, 0.0, 1000.0, 600.0], all: true }));
    assert!(!there(&bo));
}

#[test]
fn a_click_is_a_vote_while_one_votes() {
    let mut bo = Place::new(false);
    let object = bo.app.state.objects()[0].clone();
    let to = bo.app.state.aimed([-100.0, -100.0, 200.0, 200.0]);
    bo.app.state.go_to(to, false);
    let vote = Vote {
        id: 1,
        each: 2,
        named: true,
        open: true,
        mine: Vec::new(),
        results: Vec::new(),
    };
    bo.state(|state| state.vote = Some(vote));
    let at = |bo: &Place| {
        bo.app.state.board_view().point([50.0, 30.0])
    };
    bo.press("together-cast");
    bo.acts();
    let there = at(&bo);
    bo.click(there);
    assert_eq!(bo.acts(), [Act::Put(object.id)]);
    assert!(bo.app.state.selection.is_empty());
    bo.state(|state| state.vote.as_mut().unwrap().mine = vec![(object.id, 1)]);
    bo.press(&format!("vote-{}", object.id));
    assert_eq!(bo.acts(), [Act::Take(object.id)]);
    let tally = Tally { object: object.id, count: 1, voters: vec![(1, 1)] };
    bo.state(|state| {
        let vote = state.vote.as_mut().unwrap();
        (vote.open, vote.results) = (false, vec![tally]);
    });
    assert!(!marks::votes(&bo.app.state));
    assert!(bo.find(&format!("result-{}", object.id)).is_some());
}

#[test]
fn nobody_joins_without_a_whole_code() {
    let mut ada = Place::new(true);
    ada.app.state.session = None;
    ada.app.update(|c, tx| window::open(c, tx));
    ada.pass();
    assert!(ada.find("together-start").is_some() && ada.find("together-board").is_some());
    ada.press("together-join");
    assert!(ada.find("together-code").is_some() && ada.find("together-paste").is_some());
    ada.press("together-go");
    assert!(ada.app.state.session.is_none());
}

#[test]
fn only_the_host_has_the_controls_of_the_host() {
    let mut bo = Place::new(false);
    bo.app.update(|c, tx| window::open(c, tx));
    bo.pass();
    assert!(bo.find("together-labels").is_some());
    for key in ["together-freeze", "together-timer", "together-vote", "together-private"] {
        assert!(bo.find(key).is_none(), "{key}");
    }
    let mut ada = Place::new(true);
    ada.app.update(|c, tx| window::open(c, tx));
    ada.pass();
    for key in ["together-freeze", "together-timer", "together-vote", "together-call"] {
        assert!(ada.find(key).is_some(), "{key}");
    }
    for key in ["together-private", "together-no-pointers", "together-keeps"] {
        assert!(ada.find(key).is_some(), "{key}");
    }
    ada.app.update(|c, tx| window::close(c, tx));
    let timer = Timer { left: 90_000, running: true };
    ada.state(|state| (state.timer, state.frozen) = (Some(timer), true));
    ada.acts();
    ada.press("together-pause");
    ada.press("together-thaw");
    assert_eq!(ada.acts(), [Act::Pause, Act::Freeze(false)]);
}

#[test]
fn a_file_of_the_host_has_the_hidden_notes_and_nothing_of_the_session() {
    let mut ada = Place::new(true);
    let real = ada.app.state.objects()[0].clone();
    let id = fresh();
    ada.state(|state| state.rules = Rules { private: true, ..Rules::default() });
    ada.hear(News::Hidden(vec![(id, Some(real.with(|o| o.id = id)))]));
    let c = &mut ada.app.state;
    let guarded = real.with(|o| (o.guard, o.locked) = (Guard::Host, true));
    let cover = real.with(|o| (o.guard, o.id) = (Guard::Cover, id));
    let mut doc = c.doc(None);
    let sheet = Arc::make_mut(&mut doc.pages[0]);
    (sheet.objects, sheet.version) = (vec![guarded, cover], fresh());
    c.take(&doc);
    let board = file::mugen_format::decode(&file::mugen_format::encode(&c.board()).unwrap());
    let Ok(board) = board else { panic!("it does not come back") };
    let all = &board.pages[0].objects;
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|o| o.guard == Guard::None));
}
