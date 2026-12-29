//! Where the others are on the page: their pointers, each with a name, and what they are drawing.

use super::Pointers;
use super::net::Ask;
use super::wire::{self, Ink, Live};
use crate::app_settings::Set;
use crate::canvas::Canvas;
use crate::interface::motion::{self, HOVER, LEAVE, Paced};
use crate::interface::theme::{self, PEOPLE};
use crate::object::Object;
use crate::object::frame::View;
use crate::object::ink::Look;
use crate::tools::laser::{self, Glow};
use rune::{Color, El, LineCap, Shape, TextStyle, Transition, Tx, el, text};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

/// Seconds between two looks at the pointer here.
const APART: f64 = 1.0 / 30.0;
/// How fast a pointer gets to where it was last heard of, a second.
const PULL: f64 = 22.0;
/// Seconds that finished ink waits for the object it became.
const STAYS: f64 = 2.0;
/// The numbers of a stroke before its samples, and how many of those go along at most.
const HEAD: usize = 12;
const MOST: usize = 30_000;
/// A pointer in a box of 48, and where in it the tip is.
const ARROW: &str = "M8 6L17 39L22.5 25L37 21Z";
const TIP: f32 = 7.0;
const SIZE: f32 = 26.0;

struct Other {
    page: u64,
    to: Option<[f64; 2]>,
    at: [f64; 2],
    ink: Option<Drawing>,
    glow: Glow,
}

/// A stroke somebody is drawing.
struct Drawing {
    id: u64,
    look: Look,
    samples: Vec<f64>,
    shown: Arc<Object>,
    /// The clock when it was last heard of.
    since: f64,
}

/// What was last told of the stroke that is being drawn here.
struct Told {
    id: u64,
    look: Look,
    samples: Vec<f64>,
}

#[derive(Default)]
pub struct Others {
    all: HashMap<u64, Other>,
    /// What the others know of this pointer, and the clock when they were told.
    told: Option<(u64, Option<[f64; 2]>)>,
    ink: Option<Told>,
    since: f64,
    step: Option<f64>,
}

impl Others {
    pub fn hear(&mut self, who: u64, live: Live, clock: f64) {
        let Live {
            page,
            at,
            ink,
            beam,
        } = live;
        let other = self.all.entry(who).or_insert(Other {
            page,
            to: None,
            at: at.unwrap_or_default(),
            ink: None,
            glow: Glow::default(),
        });
        other.glow.hear(page, beam, clock);
        // It does not fly in from where it was before.
        if let Some(at) = at.filter(|_| other.to.is_none() || other.page != page) {
            other.at = at;
        }
        if other.page != page {
            other.ink = None;
        }
        (other.page, other.to) = (page, at);
        if let Some(ink) = ink {
            other.ink = draw(other.ink.take(), ink, clock);
        }
    }

    /// The laser pointers of them all.
    pub fn glows(&mut self) -> impl Iterator<Item = &mut Glow> {
        self.all.values_mut().map(|other| &mut other.glow)
    }

    /// Tells of the pointer and the ink here anew, and forgets the ink of the others if that is
    /// `private` now.
    pub fn renew(&mut self, private: bool) {
        (self.told, self.ink) = (None, None);
        if private {
            self.all.values_mut().for_each(|other| other.ink = None);
        }
    }

    /// Forgets whoever is gone.
    pub fn keep(&mut self, ids: &HashSet<u64>) {
        self.all.retain(|id, _| ids.contains(id));
        // Whoever is new knows nothing yet.
        self.told = None;
        self.ink = None;
    }
}

/// A stroke with what came of it since. `None` if something in between is missing, or if it is no
/// stroke.
fn draw(had: Option<Drawing>, ink: Ink, clock: f64) -> Option<Drawing> {
    let had = had.filter(|had| had.id == ink.id);
    let (look, mut samples) = match (had, ink.look) {
        (Some(had), look) => (look.unwrap_or(had.look), had.samples),
        (None, Some(look)) => (look, Vec::new()),
        (None, None) => return None,
    };
    if ink.from > samples.len() || ink.head.len() != HEAD {
        return None;
    }
    samples.truncate(ink.from);
    samples.extend(ink.samples);
    let mut numbers = ink.head;
    numbers.extend(&samples);
    let mut shown = Object::ink(wire::drawn(look.clone(), &numbers)?);
    shown.id = ink.id;
    Some(Drawing {
        id: ink.id,
        look,
        samples,
        shown: Arc::new(shown),
        since: clock,
    })
}

/// The colours of somebody on this page.
pub(super) fn color(c: &Canvas, hue: usize) -> Color {
    let paper = c.paper().fill(c.theme());
    person(hue, theme::is_light(paper))
}

/// The colour that is somebody's, on light or dark ground.
pub fn person(hue: usize, light: bool) -> Color {
    let all = PEOPLE[usize::from(!light)];
    Color::srgb(all[hue % all.len()])
}

/// Runs each frame: tells of the pointer and the ink here, and moves those of the others.
pub fn step(c: &mut Canvas, clock: f64, tx: &mut Tx) -> bool {
    let plays = c.plays(Set::Feedback);
    let page = c.active_page_id() as u64;
    let at = c.hover.filter(|_| !c.overview).map(|at| c.world(at));
    let at = at.filter(|at| at.iter().all(|v| v.is_finite()));
    let ink = match (&c.live, &c.work) {
        (Some(stroke), crate::tools::Work::Pencil(state)) => Some((state.id, stroke)),
        _ => None,
    };
    let shines = laser::shines(c);
    let Some(session) = c.session.as_mut().filter(|session| session.live()) else {
        return false;
    };
    let draws = !(session.level() == super::Level::View
        || session.frozen()
        || session.state.rules.private);
    let alone = session.people.len() < 2;
    let others = &mut session.others;
    let mut news = None;
    if !alone {
        let left = APART - (clock - others.since);
        let moved = others.told != Some((page, at)) || c.laser.news(shines);
        let drawn = ink.filter(|_| draws);
        if (moved || drawn.is_some()) && left > 0.0 {
            tx.wake_after(Duration::from_secs_f64(left));
        } else {
            // A pen that rests is still there.
            let rests = clock - others.since > STAYS / 4.0;
            if drawn.is_some() {
                tx.wake_after(Duration::from_secs_f64(STAYS / 4.0));
            }
            let ink = drawn.and_then(|(id, stroke)| told(&mut others.ink, id, stroke, rests));
            if moved || ink.is_some() {
                others.told = Some((page, at));
                others.since = clock;
                let beam = c.laser.tell(shines);
                news = Some(Live {
                    page,
                    at,
                    ink,
                    beam,
                });
            }
        }
    }
    let since = others.step.replace(clock).unwrap_or(clock);
    let share = if plays {
        1.0 - (-PULL * (clock - since).clamp(0.0, 0.05) * motion::rate()).exp()
    } else {
        1.0
    };
    let mut moves = false;
    for other in others.all.values_mut().filter(|other| other.page == page) {
        if let Some(to) = other.to.filter(|to| *to != other.at) {
            let near = (0..2).all(|i| (to[i] - other.at[i]).abs() < 0.05);
            for (at, to) in other.at.iter_mut().zip(to) {
                *at = if near { to } else { *at + (to - *at) * share };
            }
            moves = true;
        }
    }
    let mut ended = false;
    let here = others.all.values().any(|other| other.ink.is_some());
    if here {
        for other in others.all.values_mut() {
            if other
                .ink
                .as_ref()
                .is_some_and(|ink| clock - ink.since > STAYS)
            {
                other.ink = None;
                ended = true;
            }
        }
        tx.wake_after(Duration::from_secs_f64(STAYS / 4.0));
    }
    if let Some(live) = news {
        session.ask(Ask::Live(live));
    }
    if moves {
        tx.wake_after(Duration::ZERO);
    } else {
        // The next move sets off from then, not from the last one.
        session.others.step = None;
    }
    moves | ended
}

/// What is new about a stroke since the others were last told. Nothing new is only worth telling if
/// it `rests`.
fn told(
    before: &mut Option<Told>,
    id: u64,
    stroke: &crate::object::ink::Stroke,
    rests: bool,
) -> Option<Ink> {
    let numbers = stroke.numbers();
    let (head, samples) = numbers.split_at_checked(HEAD)?;
    let had = before.as_ref().filter(|told| told.id == id);
    let same = had.map_or(0, |had| {
        let both = had.samples.iter().zip(samples);
        both.take_while(|(a, b)| a == b).count()
    });
    let look = had.is_none_or(|had| had.look != stroke.look);
    let still = had.is_some_and(|had| had.samples.len() == samples.len() && same == samples.len());
    if still && !look && !rests || samples.len() - same > MOST {
        return None;
    }
    *before = Some(Told {
        id,
        look: stroke.look.clone(),
        samples: samples.to_vec(),
    });
    Some(Ink {
        id,
        head: head.to_vec(),
        look: look.then(|| stroke.look.clone()),
        from: same,
        samples: samples[same..].to_vec(),
    })
}

/// The strokes others are drawing on this page, until the finished ones are there.
pub fn inks(c: &Canvas) -> Vec<Arc<Object>> {
    let Some(session) = &c.session else {
        return Vec::new();
    };
    let page = c.active_page_id() as u64;
    let here = (session.others.all.iter()).filter(|(_, other)| other.page == page);
    let mut all: Vec<_> = here
        .filter_map(|(who, other)| Some((*who, other.ink.as_ref()?)))
        .filter(|(_, ink)| c.objects().iter().all(|object| object.id != ink.id))
        .collect();
    all.sort_by_key(|(who, _)| *who);
    all.into_iter().map(|(_, ink)| ink.shown.clone()).collect()
}

/// The laser pointers of the others on this page, in the colours that are theirs, with where each
/// is while it is on and whether it may darken the board.
pub fn lights(c: &Canvas) -> Vec<(&Glow, Color, Option<[f64; 2]>, bool)> {
    let Some(session) = &c.session else {
        return Vec::new();
    };
    let page = c.active_page_id() as u64;
    let people = session.people.iter().filter(|p| p.id != session.you);
    let all = people.filter_map(|p| Some((p, session.others.all.get(&p.id)?)));
    all.filter(|(_, other)| other.page == page)
        .map(|(p, other)| {
            let at = other.to.filter(|_| other.glow.on_now()).map(|_| other.at);
            let may = p.level != super::Level::View;
            (&other.glow, color(c, p.hue), at, may)
        })
        .collect()
}

/// Somebody's pointer in a box of `SIZE`, with what they are called if that is to show.
pub(super) fn pointer(name: Option<String>, color: Color) -> El {
    let edge = if theme::is_light(color) {
        Color::BLACK
    } else {
        Color::WHITE
    };
    let arrow = Shape::new()
        .stroke_svg(ARROW, 5.0, LineCap::Round, edge)
        .fill_svg(ARROW, color)
        .view_box(48.0, 48.0);
    let name = name.map(|name| {
        el().absolute(SIZE * 0.62, SIZE * 0.78)
            .px(7.0)
            .py(2.5)
            .radius(9.0)
            .fill(color)
            .child(
                text(name)
                    .font(TextStyle::new(11.5, 600.0))
                    .color(edge)
                    .max_w(140.0)
                    .truncate(),
            )
    });
    el().size(SIZE, SIZE)
        .a11y_hidden()
        .child(el().size(SIZE, SIZE).shape(arrow))
        .children(name)
}

/// The pointers of the others on this page.
pub fn view(c: &Canvas, view: &View) -> Vec<El> {
    let Some(session) = c.session.as_ref().filter(|session| {
        let rules = &session.state.rules;
        let hides = rules.private || rules.no_cursors || session.pointers == Pointers::None;
        !c.calm.focus && !hides
    }) else {
        return Vec::new();
    };
    let named = session.pointers == Pointers::All;
    let page = c.active_page_id() as u64;
    let [w, h] = view.size.map(|v| v as f32);
    let mut all = Vec::new();
    for person in session.people.iter().filter(|p| p.id != session.you) {
        let Some(other) = session.others.all.get(&person.id) else {
            continue;
        };
        if other.page != page || other.to.is_none() {
            continue;
        }
        let [x, y] = view.point(other.at);
        if !(-SIZE..w + SIZE).contains(&x) || !(-SIZE..h + SIZE).contains(&y) {
            continue;
        }
        let name = named.then(|| person.name.clone());
        all.push(
            pointer(name, color(c, person.hue))
                .key(format!("person-{}", person.id))
                .absolute(x - TIP * SIZE / 48.0, y - TIP * SIZE / 48.0)
                .layer_opacity(crate::interface::auto_hide::others(c))
                .instant_changes()
                .transition(Transition::opacity().paced(HOVER, LEAVE)),
        );
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::ink::Stroke;

    #[test]
    fn a_stroke_grows_there_as_it_does_here() {
        let mut stroke = Stroke::new([0.0; 2], None, 1.0, 0.0);
        let (mut before, mut drawing) = (None, None);
        for i in 1..40 {
            stroke.extend([f64::from(i) * 9.0, f64::from(i * i % 50)], None, 1.0);
            if i % 3 == 0 {
                let ink = told(&mut before, 5, &stroke, false).unwrap();
                drawing = draw(drawing, ink, 0.0);
                let shown = drawing.as_ref().unwrap().shown.stroke().unwrap();
                assert_eq!(shown.numbers(), stroke.numbers());
            }
        }
        // One that misses its beginning is no stroke.
        stroke.extend([900.0, 0.0], None, 1.0);
        let ink = told(&mut before, 5, &stroke, false).unwrap();
        assert!(ink.from > 0 && draw(None, ink, 0.0).is_none());
    }
}
