//! Sequence diagrams: who takes part side by side, and what they tell each other from the top
//! down. The messages hold on to those they go between, so they follow when one is moved.

use super::scan::clean;
use super::{Fault, Node, Paint, Read, boxed, first, holder, letters};
use crate::object::frame::Frame;
use crate::object::shape::label::Side;
use crate::object::shape::{self, Bind, Dash, Fill, Head, ShapeBody, set_ends};
use crate::object::text::{self, Sizing, TextBody};
use crate::object::{Body, Object};
use std::sync::Arc;

type P = [f64; 2];

/// The arrows, the longer ones first: their heads and whether the line is dashed.
const ARROWS: [(&str, [Head; 2], bool); 10] = [
    ("<<-->>", [Head::Triangle, Head::Triangle], true),
    ("<<->>", [Head::Triangle, Head::Triangle], false),
    ("-->>", [Head::None, Head::Triangle], true),
    ("->>", [Head::None, Head::Triangle], false),
    ("-->", [Head::None, Head::None], true),
    ("->", [Head::None, Head::None], false),
    ("--x", [Head::None, Head::Bar], true),
    ("-x", [Head::None, Head::Bar], false),
    ("--)", [Head::None, Head::Arrow], true),
    ("-)", [Head::None, Head::Arrow], false),
];
/// Room between two of them at least, and between two messages.
const LEAST: f64 = 150.0;
const STEP: f64 = 26.0;
/// Half the width of the bar on somebody who is busy.
const BUSY: f64 = 5.0;

struct Actor {
    id: String,
    node: Node,
    size: P,
    x: f64,
}

enum Happens {
    Message {
        ends: [usize; 2],
        words: String,
        heads: [Head; 2],
        dashed: bool,
    },
    Note {
        /// The first and the last it is about, and on which side of them it is.
        about: [usize; 2],
        side: i8,
        words: String,
    },
    Busy(usize, bool),
    Opens(String, Paint),
    /// Another part of the same frame.
    Else(String),
    Closes,
}

/// Those who take part, in the order they were named in.
fn actor(all: &mut Vec<Actor>, id: &str) -> Option<usize> {
    let id = id.trim();
    if id.is_empty() {
        return None;
    }
    if let Some(at) = all.iter().position(|a| a.id == id) {
        return Some(at);
    }
    all.push(Actor {
        id: id.into(),
        node: Node::new(id, &clean(id), "rounded"),
        size: [0.0; 2],
        x: 0.0,
    });
    Some(all.len() - 1)
}

fn message(all: &mut Vec<Actor>, line: &str, happens: &mut Vec<Happens>) -> Option<()> {
    let (own, words) = line.split_once(':').unwrap_or((line, ""));
    // Names have dashes in them too, so the first arrow counts.
    let found = own.char_indices().find_map(|(at, _)| {
        let arrow = ARROWS.iter().find(|(sign, ..)| own[at..].starts_with(sign))?;
        (at > 0).then_some((at, arrow))
    });
    let (at, (sign, heads, dashed)) = found?;
    let mut to = own[at + sign.len()..].trim();
    let busy = to.starts_with('+');
    let done = to.starts_with('-');
    to = to.trim_start_matches(['+', '-']);
    let ends = [actor(all, &own[..at])?, actor(all, to)?];
    happens.push(Happens::Message {
        ends,
        words: clean(words),
        heads: *heads,
        dashed: *dashed,
    });
    if busy {
        happens.push(Happens::Busy(ends[1], true));
    }
    if done {
        happens.push(Happens::Busy(ends[0], false));
    }
    Some(())
}

/// What a line tells. `open` holds for each frame that is open whether it shows.
fn statement(
    all: &mut Vec<Actor>,
    line: &str,
    happens: &mut Vec<Happens>,
    open: &mut Vec<bool>,
    numbers: &mut bool,
) -> Option<()> {
    let word = first(line);
    let rest = line[word.len()..].trim();
    match word {
        "create" => return statement(all, rest, happens, open, numbers),
        "participant" | "actor" if !rest.is_empty() => {
            let (id, words) = rest.split_once(" as ").unwrap_or((rest, rest));
            let id = id.split("@{").next().unwrap_or(id);
            let at = actor(all, id)?;
            if rest.contains(" as ") {
                all[at].node.words = clean(words);
            }
            if word == "actor" {
                all[at].node.shape = "flow-terminator";
            }
        }
        "activate" => happens.push(Happens::Busy(actor(all, rest)?, true)),
        "deactivate" => happens.push(Happens::Busy(actor(all, rest)?, false)),
        "autonumber" => *numbers = rest != "off",
        "Note" | "note" => {
            let (place, words) = rest.split_once(':')?;
            let place = place.trim();
            let sides = [("left of", -1), ("right of", 1), ("over", 0)];
            let (names, side) = sides.iter().find_map(|(mark, side)| {
                place.strip_prefix(mark).map(|names| (names, *side))
            })?;
            let mut about = names.split(',').map(|name| actor(all, name));
            let from = about.next()??;
            let to = about.next().unwrap_or(Some(from))?;
            happens.push(Happens::Note {
                about: [from.min(to), from.max(to)],
                side,
                words: clean(words),
            });
        }
        "loop" | "alt" | "opt" | "par" | "critical" | "break" => {
            open.push(true);
            let words = format!("{word} {}", clean(rest)).trim().to_owned();
            happens.push(Happens::Opens(words, Paint::default()));
        }
        "rect" => {
            open.push(true);
            happens.push(Happens::Opens(String::new(), Paint::default()));
        }
        // It only stands around names.
        "box" => open.push(false),
        "else" | "and" | "option" => {
            open.last().filter(|shows| **shows)?;
            happens.push(Happens::Else(clean(rest)));
        }
        "end" if rest.is_empty() => {
            if open.pop()? {
                happens.push(Happens::Closes);
            }
        }
        "destroy" | "title" | "accTitle" | "accDescr" | "link" | "links" | "properties"
            if !rest.is_empty() => {}
        _ => return message(all, line, happens),
    }
    Some(())
}

fn placed(entry: &str, look: shape::Look, rect: [f64; 4]) -> Object {
    let body = ShapeBody::new(shape::entry(entry), look);
    Object::new(Frame::around(rect), Body::Shape(body))
}

pub fn draw(lines: &[(usize, &str)]) -> Read<Vec<Arc<Object>>> {
    let (mut all, mut happens) = (Vec::new(), Vec::new());
    let (mut open, mut numbers) = (Vec::new(), false);
    for (number, line) in &lines[1..] {
        // A semicolon also ends signs such as #quot; so it does not divide a line.
        statement(&mut all, line, &mut happens, &mut open, &mut numbers)
            .ok_or_else(|| Fault::Line(*number, (*line).to_owned()))?;
        if all.len() > 60 || happens.len() > super::MOST_EDGES {
            return Err(Fault::Large);
        }
    }
    if all.is_empty() {
        return Err(Fault::Empty);
    }
    // Frames nobody closed end with the diagram.
    let left = open.into_iter().filter(|shows| *shows).count();
    happens.extend((0..left).map(|_| Happens::Closes));
    let look = letters();
    let size = |words: &str| look.measure(words, &Default::default(), None);
    if numbers {
        let mut count = 0;
        for one in &mut happens {
            if let Happens::Message { words, .. } = one {
                count += 1;
                *words = format!("{count}. {words}").trim_end().to_owned();
            }
        }
    }

    // Neighbours stand as far apart as their names and what goes between them need.
    let mut tall: f64 = 0.0;
    for actor in &mut all {
        actor.size = boxed(&actor.node).1;
        tall = tall.max(actor.size[1]);
    }
    let mut gaps: Vec<f64> = (all.windows(2))
        .map(|two| ((two[0].size[0] + two[1].size[0]) / 2.0 + 30.0).max(LEAST))
        .collect();
    for one in &happens {
        let (from, to, need) = match one {
            Happens::Message { ends: [a, b], words, .. } if a == b => {
                (*a, *a + 1, size(words)[0] + 70.0)
            }
            Happens::Message { ends, words, .. } => {
                (ends[0].min(ends[1]), ends[0].max(ends[1]), size(words)[0] + 36.0)
            }
            Happens::Note { about, side: 1, words } => {
                (about[1], about[1] + 1, size(words)[0].min(200.0) + 60.0)
            }
            Happens::Note { about, side: -1, words } if about[0] > 0 => {
                (about[0] - 1, about[0], size(words)[0].min(200.0) + 60.0)
            }
            _ => continue,
        };
        let Some(between) = gaps.get_mut(from..to) else {
            continue;
        };
        let have: f64 = between.iter().sum();
        if need > have {
            let more = (need - have) / between.len() as f64;
            between.iter_mut().for_each(|gap| *gap += more);
        }
    }
    let mut x = 0.0;
    for (i, actor) in all.iter_mut().enumerate() {
        actor.x = x;
        x += gaps.get(i).copied().unwrap_or(0.0);
    }

    let heads: Vec<Arc<Object>> = (all.iter())
        .map(|actor| {
            let size = [actor.size[0], tall];
            let frame = Frame {
                center: [actor.x, tall / 2.0],
                size,
                ..Frame::default()
            };
            Arc::new(Object::new(frame, Body::Shape(boxed(&actor.node).0)))
        })
        .collect();
    // A place on somebody's line, held on to by the box above it.
    let hold = |i: usize, y: f64, by: f64| {
        let [w, h] = heads[i].frame.size;
        Some(Bind {
            object: heads[i].id,
            at: Some([by / w, (y - tall / 2.0) / h]),
        })
    };
    let line = |binds: [Option<Bind>; 2], look: shape::Look, words: String| {
        let mut body = ShapeBody::new(shape::entry("line"), look);
        body.words = words;
        let mut object = Object::new(Frame::default(), Body::Shape(body));
        set_ends(&mut object, [[0.0; 2]; 2], binds, &heads, &[]);
        Arc::new(object)
    };
    let thin = |dash| shape::Look {
        width: 1.0,
        gap: 0.0,
        dash,
        text: letters(),
        ..shape::Look::default()
    };

    let (mut frames, mut bars, mut told) = (Vec::new(), Vec::new(), Vec::new());
    let mut busy: Vec<Vec<f64>> = vec![Vec::new(); all.len()];
    // The open frames: where each began, its words, and those in it from left to right.
    let mut open: Vec<(f64, String, Paint, [f64; 2])> = Vec::new();
    let mut y = tall + 14.0;
    let bar = |i: usize, from: f64, to: f64| {
        let look = shape::Look {
            fill: Fill::Solid,
            color: Some(0xd9dee6),
            stroke_color: Some(0x7b8494),
            width: 1.0,
            ..shape::Look::default()
        };
        let x = all[i].x;
        Arc::new(placed("rect", look, [x - BUSY, from, x + BUSY, to.max(from + 8.0)]))
    };
    for one in happens {
        // How far to the sides it goes.
        let mut wide: Option<[f64; 2]> = None;
        match one {
            Happens::Message { ends: [a, b], words, heads, dashed } => {
                let [w, h] = if words.is_empty() { [0.0; 2] } else { size(&words) };
                let look = shape::Look {
                    head_start: heads[0],
                    head_end: heads[1],
                    width: 2.0,
                    label_side: Side::Above,
                    ..thin(if dashed { Dash::Dashed } else { Dash::Solid })
                };
                if a == b {
                    let x = all[a].x + if busy[a].is_empty() { 0.0 } else { BUSY };
                    y += STEP;
                    let low = y + h.max(20.0);
                    // It is no line between two things, so it holds on to nothing.
                    let mut body = ShapeBody::new(shape::entry("polyline"), look);
                    let mut frame = Frame::default();
                    body.place(&mut frame, &[[x, y], [x + 34.0, y], [x + 34.0, low], [x, low]]);
                    told.push(Arc::new(Object::new(frame, Body::Shape(body))));
                    if !words.is_empty() {
                        told.push(beside(words, [x + 42.0, (y + low) / 2.0]));
                    }
                    wide = Some([x, x + 42.0 + w]);
                    y = low;
                } else {
                    y += STEP + h;
                    let way = if all[a].x < all[b].x { 1.0 } else { -1.0 };
                    let off = |i: usize, way: f64| if busy[i].is_empty() { 0.0 } else { way * BUSY };
                    let binds = [hold(a, y, off(a, way)), hold(b, y, off(b, -way))];
                    told.push(line(binds, look, words));
                    let [l, r] = [all[a].x.min(all[b].x), all[a].x.max(all[b].x)];
                    wide = Some([l, r]);
                }
            }
            Happens::Note { about: [a, b], side, words } => {
                let node = Node {
                    paint: Paint {
                        fill: Some(0xfff3bf),
                        line: Some(0xe0b400),
                        words: Some(0x2b2b2b),
                    },
                    ..Node::new("", &words, "flow-process")
                };
                let (body, [w, h]) = boxed(&node);
                let [l, r] = match side {
                    -1 => [all[a].x - 14.0 - w, all[a].x - 14.0],
                    1 => [all[b].x + 14.0, all[b].x + 14.0 + w],
                    _ => {
                        let middle = (all[a].x + all[b].x) / 2.0;
                        let half = (w / 2.0).max((all[b].x - all[a].x) / 2.0 + 20.0);
                        [middle - half, middle + half]
                    }
                };
                y += 16.0;
                let frame = Frame::around([l, y, r, y + h]);
                told.push(Arc::new(Object::new(frame, Body::Shape(body))));
                y += h;
                wide = Some([l, r]);
            }
            Happens::Busy(i, true) => busy[i].push(y),
            Happens::Busy(i, false) => {
                if let Some(from) = busy[i].pop() {
                    bars.push(bar(i, from, y));
                }
            }
            Happens::Opens(words, paint) => {
                y += 18.0;
                open.push((y, words, paint, [f64::MAX, f64::MIN]));
                y += STEP;
            }
            Happens::Else(words) => {
                y += 18.0;
                if let Some((.., [l, r])) = open.last() {
                    // Across the whole frame, once it is known how wide that is.
                    let (l, r) = if l < r { (*l, *r) } else { (0.0, x.max(LEAST)) };
                    let mut body = ShapeBody::new(shape::entry("line"), thin(Dash::Dashed));
                    let mut frame = Frame::default();
                    body.place(&mut frame, &[[l - 20.0, y], [r + 20.0, y]]);
                    frames.push(Arc::new(Object::new(frame, Body::Shape(body))));
                    if !words.is_empty() {
                        told.push(beside(words, [l - 12.0, y + 14.0]));
                    }
                }
                y += STEP;
            }
            Happens::Closes => {
                y += 16.0;
                if let Some((top, words, paint, [l, r])) = open.pop() {
                    let (l, r) = if l < r { (l, r) } else { (0.0, x.max(LEAST)) };
                    let need = size(&words)[0] + 30.0;
                    let [l, r] = [l - 20.0, (r + 20.0).max(l - 20.0 + need)];
                    let mut object = holder(&words, &paint, [l, top, r, y]);
                    if let Body::Shape(body) = &mut object.body {
                        body.look.text.align = crate::object::AlignX::Left;
                    }
                    frames.push(Arc::new(object));
                    wide = Some([l, r]);
                }
            }
        }
        if let (Some([l, r]), Some((.., own))) = (wide, open.last_mut()) {
            *own = [own[0].min(l), own[1].max(r)];
        }
    }
    y += 24.0;
    for (i, from) in busy.iter().enumerate().flat_map(|(i, all)| all.iter().map(move |y| (i, *y))) {
        bars.push(bar(i, from, y));
    }
    // Outer frames were closed last and lie at the bottom.
    frames.reverse();
    let lives = (0..all.len()).map(|i| {
        line([hold(i, tall, 0.0), hold(i, y, 0.0)], thin(Dash::Dashed), String::new())
    });
    let lives: Vec<_> = lives.collect();
    let parts = [frames, lives, bars, heads.clone(), told];
    Ok(parts.into_iter().flatten().collect())
}

/// Words that begin at a point.
fn beside(words: String, [x, y]: P) -> Arc<Object> {
    let look = text::Look {
        sizing: Sizing::Auto,
        align: crate::object::AlignX::Left,
        padding: 0.0,
        ..letters()
    };
    let mut body = TextBody::new(words, look);
    let mut frame = body.fit(&Frame::around([x, y, x + 1.0, y + 1.0]));
    frame.center = [x + frame.size[0] / 2.0, y];
    Arc::new(Object::new(frame, Body::Text(body)))
}
