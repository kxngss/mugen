//! Inequalities in which another letter decides which way the sign goes, one case after the other.

use super::branch::put;
use super::check::{found, holds};
use super::equation::{is_equal, solve};
use super::node::Kind::*;
use super::node::{Joint, Node, Sign};
use super::simplify::{Stuck, simple};
use super::{End, Story, UNKNOWN};
use crate::interface::i18n::label;

/// Every letter there is, or none of them, as the right side of `x \in …`.
fn numbers(all: bool) -> Node {
    Node::new(match all {
        true => Fixed(r"\mathbb{R}", 1.0),
        false => Fixed(r"\emptyset", 0.0),
    })
}

fn opposite(sign: Sign) -> Sign {
    match sign {
        Sign::Less => Sign::Least,
        Sign::Most => Sign::More,
        Sign::More => Sign::Most,
        Sign::Least => Sign::Less,
        other => other,
    }
}

/// What a condition says about its own letter, if it is about a single one. Nothing if it is never
/// true.
fn told(story: &Story, condition: Node) -> Result<Option<Node>, Stuck> {
    let [name] = &condition.letters()[..] else {
        return Ok(Some(condition));
    };
    let mut own = Story::new(&condition, story.style);
    own.deep = story.deep;
    Ok(match solve(&mut own, name)? {
        End::Done(_) => {
            // Next to what follows from it, its parts need a sign between them.
            if let List(joint @ Joint::Items, _) = &mut own.now.kind {
                *joint = Joint::Either;
            }
            Some(own.now)
        }
        End::Never(_) => None,
        End::Always(_) => return Err(label(UNKNOWN).into()),
    })
}

/// Solves `count·name < far` for every sign that `count` may have.
pub(super) fn cases(
    story: &mut Story,
    name: &str,
    sign: Sign,
    count: Node,
    far: Node,
) -> Result<End, Stuck> {
    story.deeper()?;
    let style = story.style;
    let zero = || Node::whole(0);
    let value = simple(&Node::over(far.clone(), count.clone()), style)?;
    let row = |mut all: Vec<Node>, end: Node| {
        all.push(end);
        Node::new(List(Joint::When, all))
    };
    let mut rows = Vec::new();
    for (own, sign) in [(Sign::More, sign), (Sign::Less, sign.turned())] {
        if let Some(when) = told(story, Node::rel(own, count.clone(), zero()))? {
            rows.push(row(vec![when], Node::rel(sign, Node::var(name), value.clone())));
        }
    }
    // Where it is zero the letter is gone. What is left may still depend on other letters.
    let mut places: Vec<(Node, Node)> = Vec::new();
    if let Some(when) = told(story, is_equal(count.clone(), zero()))? {
        match &count.letters()[..] {
            [own] => {
                for value in found(&when).ok_or(label(UNKNOWN))? {
                    let key = Node::var(&**own).key();
                    let far = simple(&put(&far, &key, &value), style)?;
                    places.push((is_equal(Node::var(&**own), value), far));
                }
            }
            _ => places.push((when, far)),
        }
    }
    let mut last = rows.clone();
    for (when, far) in places {
        let left = Node::rel(sign, zero(), far.clone());
        rows.push(row(vec![when.clone()], left.clone()));
        let within = |all| Node::rel(Sign::In, Node::var(name), numbers(all));
        if far.letters().is_empty() {
            let all = holds(&left, &|_| None).ok_or(label(UNKNOWN))?;
            last.push(row(vec![when], within(all)));
            continue;
        }
        for (sign, all) in [(sign.turned(), true), (opposite(sign.turned()), false)] {
            if let Some(more) = told(story, Node::rel(sign, far.clone(), zero()))? {
                last.push(row(vec![when.clone(), more], within(all)));
            }
        }
    }
    let table = |rows: Vec<Node>| Node::new(List(Joint::Stack, rows));
    story.add(
        table(rows),
        Vec::new(),
        tr!("solve.cases.divide_by_either_sign", factor = story.tex(&count)),
        tr!("solve.cases.the_sign_decides"),
    );
    story.add(
        table(last),
        Vec::new(),
        tr!("solve.cases.look_where_it_is_zero"),
        tr!("solve.cases.the_letter_is_gone_there", name = name),
    );
    Ok(End::Done(None))
}
