//! Several equations with several letters: gets one letter after the other alone and puts what it is
//! into all the others. Letters that nothing decides can be any number.

use super::equation::{Unknown, free, is};
use super::node::Kind::*;
use super::node::{Joint, Node, Q};
use super::simplify::Stuck;
use super::two_equations::{plane, put, replace, within};
use super::{End, Group, Story, UNKNOWN};
use crate::interface::i18n::label;

pub fn system(story: &mut Story) -> Result<End, Stuck> {
    let style = story.style;
    let lines = |story: &Story| match &story.now.kind {
        List(_, lines) => lines.clone(),
        _ => Vec::new(),
    };
    let mut names = story.now.letters();
    let many = lines(story).len();
    let mut open: Vec<usize> = (0..many).collect();
    let mut loose = false;
    let mut done = Vec::new();
    while !open.is_empty() {
        let now = lines(story);
        // The easiest letter to get alone: one that nothing is multiplied with, in a short equation.
        let mut best: Option<((u8, usize), usize, usize)> = None;
        let mut empty = Vec::new();
        for &i in &open {
            let all = plane(&now[i], &names, style).ok_or(label(UNKNOWN))?;
            let (rest, counts) = all.split_last().ok_or(label(UNKNOWN))?;
            let there = counts.iter().filter(|q| **q != Q::ZERO).count();
            if there == 0 {
                if *rest != Q::ZERO {
                    return Ok(End::Never(tr!("solve.systems.no_solution").into()));
                }
                empty.push(i);
            }
            for (j, count) in counts.iter().enumerate() {
                let effort = match *count {
                    Q::ZERO => continue,
                    Q::ONE => 0,
                    q if q == Q::ONE.minus() => 1,
                    _ => 2,
                };
                if best.is_none_or(|(least, ..)| (effort, there) < least) {
                    best = Some(((effort, there), i, j));
                }
            }
        }
        // It says nothing that the others have not said.
        loose |= !empty.is_empty();
        open.retain(|i| !empty.contains(i));
        let Some((_, i, j)) = best else { break };
        let own = names.remove(j);
        open.retain(|k| *k != i);
        done.push(i);
        let unknown = Unknown {
            node: Node::var(&*own),
            name: own.clone(),
            times: 1,
        };
        match within(story, i, |story| free(story, &unknown))? {
            End::Done(_) => {}
            _ => return Err(label(UNKNOWN).into()),
        }
        for to in (0..many).filter(|to| *to != i) {
            if !lines(story)[to].has(&own) {
                continue;
            }
            // What is already found has its own letter alone, and that one is another.
            replace(story, i, to, &own)?;
            within(story, to, |story| {
                story.work_out(
                    tr!("solve.equation.work_it_out"),
                    tr!("solve.equation.what_is_left_is_plain_arithmetic"),
                )?;
                Ok(End::Done(None))
            })?;
        }
    }
    if !names.is_empty() {
        let why = if loose { tr!("solve.systems.not_enough") } else { "" };
        return undecided(story, &done, &names, why);
    }
    let mut last: Vec<Node> = done.iter().map(|i| lines(story)[*i].clone()).collect();
    last.sort_by_key(|line| line.sides().map(|(_, left, _)| left.key()));
    let joint = match &story.now.kind {
        List(joint, _) => *joint,
        _ => Joint::Items,
    };
    let after = Node {
        id: story.now.id,
        kind: List(joint, last),
    };
    story.add(
        after,
        Vec::new(),
        tr!("solve.equation.put_the_answers_in_order"),
        tr!("solve.systems.all_numbers_together"),
    );
    Ok(End::Done(None))
}

/// Gives the letters that are left a name of their own that stands for any number. `done` are the
/// equations that say what the others are.
pub(super) fn undecided(
    story: &mut Story,
    done: &[usize],
    left: &[String],
    why: &str,
) -> Result<End, Stuck> {
    let List(joint, lines) = &story.now.kind else {
        return Err(label(UNKNOWN).into());
    };
    let mut lines: Vec<Node> = done.iter().map(|i| lines[*i].clone()).collect();
    let mut free = ["t", "s", "r", "p", "q", "k", "m", "n"].into_iter();
    let mut groups: Vec<Group> = Vec::new();
    let mut new = Vec::new();
    for name in left {
        let own = free.find(|own| !story.now.has(own)).ok_or(label(UNKNOWN))?;
        let letter = Node::var(own);
        lines = lines.iter().map(|line| put(line, name, &letter, &mut groups)).collect();
        lines.push(is(name, letter));
        new.push(own);
    }
    lines.sort_by_key(|line| line.sides().map(|(_, left, _)| left.key()));
    let after = Node { id: story.now.id, kind: List(*joint, lines) };
    let said = |all: Vec<String>| all.join(", ");
    let names = said(left.iter().map(|name| format!("${name}$")).collect());
    let letters = said(new.iter().map(|name| format!("${name}$")).collect());
    story.add(
        after,
        groups,
        tr!("solve.systems.let_it_be_any_number", names = names),
        tr!("solve.systems.nothing_decides_it", names = names, letters = letters),
    );
    let note = tr!("solve.systems.any_number", letters = letters);
    Ok(End::Done(Some(format!("{why} {note}").trim().into())))
}
