//! Several conditions for one letter that all have to be true: chains such as `-1 < 2x+1 < 5`, and
//! systems with inequalities in them.

use super::check::found;
use super::equation::{either, is, solve};
use super::node::Kind::*;
use super::node::{Id, Joint, Node, Q, Sign};
use super::simplify::{Stuck, anew, simple, simplify};
use super::term::powers;
use super::{Change, End, Story, Style, UNKNOWN, alone, group};
use crate::interface::i18n::label;

/// Where some numbers begin or end, and whether that one is among them.
#[derive(Clone)]
struct Edge {
    x: f64,
    node: Node,
    with: bool,
}

/// All numbers between two edges. Without one they go on for ever.
type Range = [Option<Edge>; 2];

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9 * (1.0 + b.abs())
}

/// What both of them have, or nothing.
fn overlap(a: &Range, b: &Range) -> Option<Range> {
    let pick = |i: usize| match (&a[i], &b[i]) {
        (Some(a), Some(b)) if close(a.x, b.x) => {
            Some(Edge { with: a.with && b.with, ..a.clone() })
        }
        // The higher one of two beginnings, and the lower one of two ends.
        (Some(a), Some(b)) => Some(if (a.x > b.x) == (i == 0) { a } else { b }.clone()),
        (a, b) => a.as_ref().or(b.as_ref()).cloned(),
    };
    let [low, high] = [pick(0), pick(1)];
    if let (Some(low), Some(high)) = (&low, &high) {
        let point = close(low.x, high.x);
        if point && !(low.with && high.with) || !point && low.x > high.x {
            return None;
        }
    }
    Some([low, high])
}

fn overlaps(a: &[Range], b: &[Range]) -> Vec<Range> {
    a.iter().flat_map(|a| b.iter().filter_map(|b| overlap(a, b))).collect()
}

/// The numbers an answer stands for. Nothing if it is no answer yet.
fn ranges(line: &Node, name: &str) -> Option<Vec<Range>> {
    if let List(joint, all) = &line.kind {
        let mut all = all.iter().map(|one| ranges(one, name)).collect::<Option<Vec<_>>>()?;
        if *joint != Joint::Between {
            return Some(all.concat());
        }
        let first = all.pop()?;
        return Some(all.iter().fold(first, |sum, one| overlaps(&sum, one)));
    }
    let (sign, left, right) = line.sides()?;
    // One of several answers has its number below the letter.
    let own = |node: &Node| {
        alone(node, name)
            || matches!(&node.kind, Var(all) if all.split_once('_').is_some_and(|(own, _)| own == name))
    };
    let sign = match (own(left), own(right)) {
        (true, false) => sign,
        (false, true) => sign.turned(),
        _ => return None,
    };
    let edge = |node: &Node, with: bool| {
        let x = node.value(&|_| None).filter(|x| x.is_finite())?;
        Some(Some(Edge { x, node: node.clone(), with }))
    };
    let value = if own(left) { right } else { left };
    let with = matches!(sign, Sign::Most | Sign::Least);
    Some(match sign {
        Sign::Less | Sign::Most => vec![[None, edge(value, with)?]],
        Sign::More | Sign::Least => vec![[edge(value, with)?, None]],
        Sign::Equal => {
            let points = found(line)?;
            let points = points.iter().map(|node| Some([edge(node, true)?, edge(node, true)?]));
            points.collect::<Option<_>>()?
        }
        _ => return None,
    })
}

/// These numbers as an answer. Nothing if they are all there are.
fn written(mut all: Vec<Range>, name: &str, style: Style) -> Option<Node> {
    let start = |range: &Range| range[0].as_ref().map_or(f64::NEG_INFINITY, |edge| edge.x);
    all.sort_by(|a, b| start(a).total_cmp(&start(b)));
    let sign = |edge: &Edge| if edge.with { Sign::Most } else { Sign::Less };
    let letter = || Node::var(name);
    let lines = all.into_iter().map(|range| {
        Some(match range {
            [None, None] => return None,
            [Some(low), Some(high)] if close(low.x, high.x) => is(name, low.node),
            [Some(low), None] => Node::rel(sign(&low).turned(), letter(), low.node),
            [None, Some(high)] => Node::rel(sign(&high), letter(), high.node),
            [Some(low), Some(high)] => {
                let first = Node::rel(sign(&low), low.node, letter());
                let last = Node::rel(sign(&high), letter(), high.node);
                Node::new(List(Joint::Between, vec![first, last]))
            }
        })
    });
    Some(either(lines.collect::<Option<_>>()?, style))
}

/// Whether this is the answer to a chain already.
pub(super) fn is_answer(line: &Node, name: &str) -> bool {
    matches!(line.kind, List(Joint::Between, _))
        && is_settled(line, name)
        && ranges(line, name).is_some_and(|all| !all.is_empty())
}

/// Whether nothing is left to do with a condition but to read it.
fn is_settled(line: &Node, name: &str) -> bool {
    let short = |node: &Node| node.plain().is_some_and(|q| {
        node.key() == Node::number(q, node.decimal()).key()
    });
    match &line.kind {
        List(Joint::Between, all) => all.iter().all(|one| is_settled(one, name)),
        _ => line.sides().is_some_and(|(_, a, b)| {
            alone(a, name) && short(b) || alone(b, name) && short(a)
        }),
    }
}

pub(super) fn conditions(story: &mut Story, name: &str) -> Result<End, Stuck> {
    let List(joint, lines) = &story.now.kind else {
        return Err(label(UNKNOWN).into());
    };
    if *joint != Joint::Between {
        // `x < -2; x > 2` may just as well be an answer with two parts.
        let settled = *joint == Joint::Items && lines.iter().all(|line| is_settled(line, name));
        return match system(story, name)? {
            End::Never(_) if settled => Err(label(UNKNOWN).into()),
            end => Ok(end),
        };
    }
    let lines = lines.clone();
    let flat = story.style == Style::American && chain(story, name)?;
    if !flat {
        let mut apart = lines.clone();
        if let Rel(_, middle, _) = &mut apart[1].kind {
            **middle = anew(middle);
        }
        story.add(
            Node::new(List(Joint::Stack, apart)),
            Vec::new(),
            tr!("solve.ranges.split_it_into_two"),
            tr!("solve.ranges.both_have_to_be_true"),
        );
        return system(story, name);
    }
    let all = ranges(&story.now, name).ok_or(label(UNKNOWN))?;
    if all.is_empty() {
        return Ok(End::Never(tr!("solve.ranges.no_number_fits_all").into()));
    }
    let after = written(all, name, story.style).ok_or(label(UNKNOWN))?;
    story.add(
        after,
        Vec::new(),
        tr!("solve.ranges.keep_what_fits_all"),
        tr!("solve.ranges.only_where_they_overlap"),
    );
    Ok(End::Done(None))
}

/// Solves one condition after the other and keeps the numbers that fit all of them.
fn system(story: &mut Story, name: &str) -> Result<End, Stuck> {
    story.deeper()?;
    let List(joint, lines) = &story.now.kind else {
        return Err(label(UNKNOWN).into());
    };
    let (id, joint, mut lines) = (story.now.id, *joint, lines.clone());
    let mut all: Vec<Range> = vec![[None, None]];
    for i in 0..lines.len() {
        let mut own = Story::new(&lines[i], story.style);
        own.deep = story.deep;
        let end = match &lines[i].kind {
            List(Joint::Between, _) => conditions(&mut own, name)?,
            _ if ranges(&lines[i], name).is_some() => End::Done(None),
            _ => solve(&mut own, name)?,
        };
        for change in own.all {
            lines[i] = change.after;
            // Next to others, the parts of one answer need a sign between them that says so.
            if let List(joint @ Joint::Items, _) = &mut lines[i].kind {
                *joint = Joint::Either;
            }
            let kind = List(joint, lines.clone());
            story.push(Change { after: Node { id, kind }, ..change });
        }
        match end {
            End::Done(_) => {
                let own = ranges(&lines[i], name).ok_or(label(UNKNOWN))?;
                all = overlaps(&all, &own);
            }
            End::Always(_) => {}
            never => return Ok(never),
        }
    }
    if all.is_empty() {
        return Ok(End::Never(tr!("solve.ranges.no_number_fits_all").into()));
    }
    let Some(after) = written(all, name, story.style) else {
        return Ok(End::Always(tr!("solve.sign.every_number", tests = "").trim().into()));
    };
    story.add(
        after,
        Vec::new(),
        tr!("solve.ranges.keep_what_fits_all"),
        tr!("solve.ranges.only_where_they_overlap"),
    );
    Ok(End::Done(None))
}

/// Does the same to all three parts of a chain until the letter stands alone in the middle. Tells
/// whether that is possible.
fn chain(story: &mut Story, name: &str) -> Result<bool, Stuck> {
    let parts = |story: &Story| -> Option<([Sign; 2], [Node; 3])> {
        let List(_, lines) = &story.now.kind else { return None };
        let [(first, low, middle), (last, _, high)] = [lines[0].sides()?, lines[1].sides()?];
        Some(([first, last], [low.clone(), middle.clone(), high.clone()]))
    };
    let id = story.now.id;
    let whole = |signs: [Sign; 2], [low, middle, high]: [Node; 3]| Node {
        id,
        kind: List(
            Joint::Between,
            vec![Node::rel(signs[0], low, middle.clone()), Node::rel(signs[1], middle, high)],
        ),
    };
    let (mut signs, mut all) = parts(story).ok_or(label(UNKNOWN))?;
    let line = |node: &Node| powers(node, name).filter(|all| all.len() == 2);
    if line(&all[1]).is_none() || all[0].has(name) || all[2].has(name) {
        return Ok(false);
    }
    for i in 0..3 {
        for change in simplify(&all[i], story.style)? {
            all[i] = change.after;
            story.push(Change { after: whole(signs, all.clone()), ..change });
        }
    }
    let [number, _] = line(&all[1]).ok_or(label(UNKNOWN))?[..] else {
        return Ok(false);
    };
    let decimal = all.iter().any(Node::decimal);
    let both = |story: &mut Story,
                all: &mut [Node; 3],
                next: [Node; 3],
                new: Vec<Id>,
                signs,
                what: String,
                why: String|
     -> Result<(), Stuck> {
        let groups = new.into_iter().map(|id| group([], [id])).collect();
        story.add(whole(signs, next.clone()), groups, what, why);
        let mut groups = Vec::new();
        for (own, next) in all.iter_mut().zip(next) {
            *own = simple(&next, story.style)?;
            if own.id != next.id {
                groups.push(group([next.id], [own.id]));
            }
        }
        story.add(
            whole(signs, all.clone()),
            groups,
            tr!("solve.equation.work_it_out"),
            tr!("solve.equation.what_is_left_is_plain_arithmetic"),
        );
        Ok(())
    };
    let order = |flip: &str| tr!("solve.ranges.all_parts_alike", flip = flip);
    if number != Q::ZERO {
        let size = Node::number(if number.top < 0 { number.minus() } else { number }, decimal);
        let term = story.tex(&size);
        let what = if number.top < 0 {
            tr!("solve.ranges.add_to_all_parts", term = term)
        } else {
            tr!("solve.ranges.subtract_from_all_parts", term = term)
        };
        let terms = [0; 3].map(|_| if number.top < 0 { anew(&size) } else { anew(&size).minus() });
        let ids = terms.iter().map(|term| term.id).collect();
        let mut terms = terms.into_iter();
        let next = all.each_ref().map(|part| {
            Node::sum(part.terms().into_iter().chain(terms.next()).collect())
        });
        both(story, &mut all, next, ids, signs, what, order(""))?;
    }
    let count = line(&all[1]).ok_or(label(UNKNOWN))?[1];
    if !count.is_whole() && !(decimal && count.ends()) {
        let by = Node::whole(count.low);
        let what = tr!("solve.ranges.multiply_all_parts", factor = story.tex(&by));
        let next = all.each_ref().map(|part| Node::product(vec![anew(&by), part.clone()]));
        let ids = next.iter().filter_map(|one| Some(one.parts().first()?.id)).collect();
        both(story, &mut all, next, ids, signs, what, order(""))?;
    }
    let count = line(&all[1]).ok_or(label(UNKNOWN))?[1];
    if count != Q::ONE {
        let by = Node::number(count, decimal);
        let what = tr!("solve.ranges.divide_all_parts", factor = story.tex(&by));
        let next = all.each_ref().map(|part| Node::over(part.clone(), anew(&by)));
        let ids = next.iter().filter_map(|one| Some(one.parts().last()?.id)).collect();
        let mut flip = "";
        if count.top < 0 {
            signs = signs.map(Sign::turned);
            flip = tr!("solve.equation.dividing_by_a_negative_also_turns_the");
        }
        both(story, &mut all, next, ids, signs, what, order(flip))?;
    }
    if matches!(signs[0], Sign::More | Sign::Least) {
        let [low, middle, high] = all;
        story.add(
            whole([signs[1].turned(), signs[0].turned()], [high, middle, low]),
            Vec::new(),
            tr!("solve.equation.swap_the_sides"),
            tr!("solve.equation.the_sign_turns_around_with_them_so"),
        );
    }
    Ok(true)
}
