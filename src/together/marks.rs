//! What a session shows on the objects: who made them, the votes, and that the host has locked one.

use super::cursors::person;
use super::host_controls::act;
use super::rules::Act;
use super::status_chips::tag;
use super::{Session, live};
use crate::app::features;
use crate::canvas::Canvas;
use crate::interface::panel_controls::pressable;
use crate::interface::{icons, theme};
use crate::object::frame::View;
use crate::object::{Guard, Object};
use crate::tools::select::arrange::Action;
use rune::{Color, El};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// A second label of one person within so many points says nothing new.
const CELL: [f64; 2] = [130.0, 44.0];
// shortcut: labels stop at this many, thin them out evenly if boards are looked at from far away.
const MOST: usize = 200;
/// How many names a result has room for.
const NAMES: usize = 3;

impl Session {
    /// Who made an object, if that may be known here. Also of one's own hidden notes.
    fn author(&self, object: u64) -> Option<u64> {
        let own = self.mine.contains(&object).then_some(self.you);
        self.authors.get(&object).copied().or(own)
    }

    fn name(&self, who: u64) -> String {
        let name = self.names.get(&who).map_or("", String::as_str);
        let you = if who == self.you { tr!("together.window.you") } else { "" };
        format!("{name}{you}")
    }
}

/// Whether a click on the board is a vote.
pub fn votes(c: &Canvas) -> bool {
    live(c).is_some_and(|session| session.votes)
}

/// Gives what is at a point of the window a vote.
pub fn vote(c: &mut Canvas, at: [f32; 2]) {
    let (at, slack) = (c.world(at), 5.0 / c.zoom());
    let shows = |o: &&Arc<Object>| c.shows(o) && o.guard != Guard::Cover;
    let hit = c.near(at, slack).filter(shows).find(|o| o.shows(at, slack));
    let Some(hit) = hit else { return };
    // A group is one thing to vote for, known by the lowest of it.
    let group = |o: &&Arc<Object>| hit.group.is_some() && o.group == hit.group;
    let object = c.objects().iter().filter(shows).find(group).unwrap_or(hit).id;
    let left = |session: &Session| session.state.vote.as_ref().map_or(0, |vote| vote.left());
    if live(c).is_some_and(|session| left(session) == 0) {
        // The host still takes it if one was for something that is gone now.
        let all = c.pages().iter().flat_map(|page| &page.objects);
        let gone = |(id, _): &(u64, u32)| !all.clone().any(|o| o.id == *id);
        let vote = live(c).and_then(|session| session.state.vote.as_ref());
        if !vote.is_some_and(|vote| vote.mine.iter().any(gone)) {
            return c.say(tr!("together.you_have_no_votes_left"));
        }
    }
    act(c, Act::Put(object));
}

/// Everything that lies over the page.
pub fn view(c: &Canvas, view: &View) -> Vec<El> {
    let Some(session) = live(c) else {
        return Vec::new();
    };
    let mut all = Vec::new();
    if session.labels && features::places::has("together-labels") && !c.calm.focus {
        all.extend(authors(c, session, view));
    }
    all.extend(ballots(c, session, view));
    all.extend(lock(c, session, view));
    all
}

/// The left, top and bottom of an object in the window, if it shows there.
fn place(c: &Canvas, object: &Object, view: &View) -> Option<[f64; 3]> {
    let around = object.frame.bounds(0.0);
    let there = c.shows(object) && view.shows(around);
    let [l, t, _, b] = view.rect(around);
    there.then_some([l, t, b])
}

fn authors(c: &Canvas, session: &Session, view: &View) -> Vec<El> {
    let light = theme::is_light(c.paper().fill(c.theme()));
    let hues: HashMap<u64, usize> = session.people.iter().map(|p| (p.id, p.hue)).collect();
    let mut taken = HashSet::new();
    let shown = c.objects().iter().rev().filter(|o| o.guard != Guard::Cover);
    shown
        .filter_map(|object| {
            let who = session.author(object.id)?;
            let [l, _, b] = place(c, object, view)?;
            let cell = [l / CELL[0], b / CELL[1]].map(|v| v.floor() as i64);
            if !taken.insert((who, cell)) {
                return None;
            }
            // Whoever has left has no colour any more.
            let ground = hues.get(&who).map_or(Color::srgb(0x6e6e73), |hue| person(*hue, light));
            let ink = if theme::is_light(ground) { Color::BLACK } else { Color::WHITE };
            Some(
                tag(session.name(who), None, [ground, ink])
                    .key(format!("author-{}", object.id))
                    .absolute(l as f32, b as f32 + 4.0),
            )
        })
        .take(MOST)
        .collect()
}

/// One's own votes while a vote is open, and what came of it afterwards.
fn ballots(c: &Canvas, session: &Session, view: &View) -> Vec<El> {
    let Some(vote) = &session.state.vote else {
        return Vec::new();
    };
    let t = c.theme();
    let ink = if theme::is_light(t.accent) { Color::BLACK } else { Color::WHITE };
    let objects: HashMap<u64, &Arc<Object>> = c.objects().iter().map(|o| (o.id, o)).collect();
    let at = |id: u64| {
        let object = objects.get(&id)?;
        let [l, top, _] = place(c, object, view)?;
        Some([l as f32 - 8.0, top as f32 - 12.0])
    };
    if vote.open {
        let own = vote.mine.iter().filter_map(|(id, count)| {
            let ([x, y], id) = (at(*id)?, *id);
            let name = tr!("together.take_back_a_vote");
            let mark = tag(format!("✓ {count}"), None, [t.accent, ink]);
            Some(
                pressable(format!("vote-{id}"), name, t, move |c, _| act(c, Act::Take(id)))
                    .help(name)
                    .absolute(x, y)
                    .radius(6.0)
                    .instant_changes()
                    .child(mark),
            )
        });
        return own.collect();
    }
    let results = vote.results.iter().filter_map(|tally| {
        let [x, y] = at(tally.object)?;
        let mut words = tally.count.to_string();
        let names = tally.voters.iter().take(NAMES).map(|(who, count)| {
            let name = session.names.get(who).map_or("?", String::as_str);
            if *count > 1 { format!("{name} ×{count}") } else { name.to_owned() }
        });
        let names: Vec<String> = names.collect();
        if !names.is_empty() {
            words = format!("{words} · {}", names.join(", "));
        }
        if tally.voters.len() > NAMES {
            words = format!("{words} +{}", tally.voters.len() - NAMES);
        }
        // The names there is no room for are in the tooltip.
        let everybody = tally.voters.iter().map(|(who, count)| {
            format!("{} ×{count}", session.names.get(who).map_or("?", String::as_str))
        });
        let everybody = everybody.collect::<Vec<_>>().join(", ");
        let mark = tag(words, None, [t.accent, ink])
            .key(format!("result-{}", tally.object))
            .absolute(x, y);
        Some(if everybody.is_empty() { mark } else { mark.hit().help(everybody) })
    });
    results.collect()
}

/// Tells of the lock of the host on what is selected.
fn lock(c: &Canvas, session: &Session, view: &View) -> Option<El> {
    let selected = c.selected();
    let object = selected.iter().find(|o| o.guard == Guard::Host)?;
    let [l, t, _] = place(c, object, view)?;
    let words = if session.hosting {
        tr!("together.locked_for_guests")
    } else {
        tr!("together.locked_by_the_host")
    };
    let theme = c.theme();
    let mark = tag(
        words.into(),
        Some(icons::action(Action::LockGuests)),
        [theme.surface.alpha(0.96), theme.readout],
    );
    Some(mark.key("host-lock").absolute(l as f32, t as f32 - 28.0))
}
