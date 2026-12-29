//! Two equations in two letters of which at least one is no line, such as a circle and a line: gets
//! a letter or its square alone and puts it into the other equation.

use super::branch::put;
use super::check::found;
use super::equation::{Unknown, free, solve};
use super::near::roots;
use super::node::Kind::*;
use super::node::{Joint, Node, Q, Sign};
use super::simplify::{Stuck, anew, simple};
use super::term::Term;
use super::two_equations::within;
use super::{End, Story, UNKNOWN, alone};
use crate::interface::i18n::label;

fn lines(story: &Story) -> Vec<Node> {
    match &story.now.kind {
        List(_, lines) => lines.clone(),
        _ => Vec::new(),
    }
}

/// The terms of an equation with everything on one side.
fn gathered(line: &Node, story: &Story) -> Option<Vec<Node>> {
    let (_, left, right) = line.sides()?;
    let whole = Node::sum(vec![left.clone(), anew(right).minus()]);
    Some(simple(&whole, story.style).ok()?.terms())
}

/// How hard it is to get a letter of an equation alone, and whether that is only its square.
fn effort(line: &Node, other: &Node, name: &str, story: &Story) -> Option<(u8, i64)> {
    let (_, left, right) = line.sides()?;
    if alone(left, name) && !right.has(name) {
        return Some((0, 1));
    }
    let (own, rest): (Vec<Node>, Vec<Node>) =
        (gathered(line, story)?.into_iter()).partition(|term| term.has(name));
    let [own] = &own[..] else { return None };
    let own = Term::of(own)?;
    let clean = own.bases.iter().all(|(base, _)| base.letters().is_empty() || alone(base, name));
    match own.degree(name)? {
        1 if clean => Some((if own.count.top.abs() == own.count.low { 1 } else { 2 }, 1)),
        // `xy = 6` leaves no room for a letter that is zero, so dividing by it is fine.
        1 => {
            let far = simple(&Node::sum(rest), story.style).ok()?;
            (far.plain()? != Q::ZERO).then_some((3, 1))
        }
        2 if clean => {
            let mut there = gathered(other, story)?.into_iter().filter(|term| term.has(name));
            let square = |term: Node| Term::of(&term).and_then(|term| term.degree(name)) == Some(2);
            there.all(square).then_some((4, 2))
        }
        _ => None,
    }
}

pub(super) fn system(story: &mut Story) -> Result<End, Stuck> {
    let unknown = || label(UNKNOWN);
    let style = story.style;
    let names = story.now.letters();
    let given = lines(story);
    let mut best: Option<((u8, i64), usize, usize)> = None;
    for i in 0..2 {
        for (j, name) in names.iter().enumerate() {
            let Some(own) = effort(&given[i], &given[1 - i], name, story) else {
                continue;
            };
            if best.is_none_or(|(least, ..)| own.0 < least.0) {
                best = Some((own, i, j));
            }
        }
    }
    let ((_, times), i, j) = best.ok_or_else(unknown)?;
    let (own, other) = (names[j].clone(), names[1 - j].clone());
    let node = match times {
        1 => Node::var(&*own),
        _ => Node::power(Node::var(&*own), Node::whole(2)),
    };
    let key = node.key();
    let shown = story.tex(&node);
    let alone = Unknown {
        node,
        name: own.clone(),
        times,
    };
    let End::Done(_) = within(story, i, |story| free(story, &alone))? else {
        return Err(unknown().into());
    };
    let now = lines(story);
    let (_, _, value) = now[i].sides().ok_or_else(unknown)?;
    let next = put(&now[1 - i], &key, value);
    if next.has(&own) || !next.has(&other) {
        return Err(unknown().into());
    }
    let what = tr!(
        "solve.equation.replace_name_with_term",
        name = shown,
        term = story.tex(value)
    );
    let line = next.clone();
    let end = within(story, 1 - i, |story| {
        let why = tr!("solve.equation.we_just_found_out_they_are_equal");
        story.add(next, Vec::new(), what, why);
        // Rounded numbers would not do for the other letter.
        story.deep = 1;
        solve(story, &other)
    })?;
    // Nothing the two have in common may be missing.
    let seen = roots(&line, &other, 100.0, 50).ok_or_else(unknown)?;
    let found = match end {
        End::Done(_) => found(&lines(story)[1 - i]).ok_or_else(unknown)?,
        End::Never(why) if seen.is_empty() => return Ok(End::Never(why)),
        _ => return Err(unknown().into()),
    };
    let near = |x: &f64, node: &Node| {
        node.value(&|_| None).is_some_and(|value| (value - x).abs() < 1e-4 * (1.0 + x.abs()))
    };
    if !seen.iter().all(|x| found.iter().any(|node| near(x, node))) {
        return Err(unknown().into());
    }
    let mut points: Vec<[Node; 2]> = Vec::new();
    let from = Node::var(&*other).key();
    for x in found {
        let far = put(value, &from, &x);
        let Some(size) = far.value(&|_| None).filter(|size| size.is_finite()) else {
            continue;
        };
        if times == 2 && size < -1e-9 {
            continue;
        }
        let far = simple(&far, style)?;
        let all = if times == 1 || far.is_zero() {
            vec![far]
        } else {
            let root = simple(&Node::new(Root(Box::new(far), 2)), style)?;
            vec![anew(&root), root.minus()]
        };
        for y in all {
            let point = [y, anew(&x)];
            points.push(if j == 0 { point } else { let [y, x] = point; [x, y] });
        }
    }
    if points.is_empty() {
        return Ok(End::Never(tr!("solve.systems.no_solution").into()));
    }
    let many = points.len() > 1;
    let mut rows = Vec::new();
    for (i, point) in points.into_iter().enumerate() {
        let one = |(name, value): (&String, Node)| {
            let name = if many { format!("{name}_{{{}}}", i + 1) } else { name.clone() };
            Node::rel(Sign::Equal, Node::var(name), value)
        };
        rows.push(names.iter().zip(point).map(one).collect::<Vec<_>>());
    }
    let joint = match &story.now.kind {
        List(joint, _) => *joint,
        _ => Joint::Items,
    };
    let after = if many {
        let rows = rows.into_iter().map(|row| Node::new(List(Joint::Items, row)));
        List(Joint::Stack, rows.collect())
    } else {
        List(joint, rows.remove(0))
    };
    story.add(
        Node::new(after),
        Vec::new(),
        tr!("solve.systems.find_the_other_letter", name = own),
        tr!("solve.systems.each_has_its_own_partner"),
    );
    Ok(End::Done(None))
}
