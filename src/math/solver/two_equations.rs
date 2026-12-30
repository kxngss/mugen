//! Two equations in two letters.

use super::equation::{Unknown, free};
use super::more_equations::undecided;
use super::node::Kind::*;
use super::node::{Joint, Node, Q};
use super::simplify::{Stuck, anew, simple};
use super::term::Term;
use super::{Change, End, Group, Story, Style, UNKNOWN, curves, group};

// ---------- systems ----------

/// The counts of some letters in an equation, and the number that is left. All on one side.
pub(super) fn plane(line: &Node, names: &[String], style: Style) -> Option<Vec<Q>> {
    let (_, left, right) = line.sides()?;
    let whole = Node::sum(vec![left.clone(), anew(right).minus()]);
    let mut all = vec![Q::ZERO; names.len() + 1];
    for term in simple(&whole, style).ok()?.terms() {
        let term = Term::of(&term)?;
        let i = match &term.bases[..] {
            [] => names.len(),
            [(base, 1)] => names.iter().position(|name| super::alone(base, name))?,
            _ => return None,
        };
        all[i] = all[i].plus(term.count)?;
    }
    Some(all)
}

/// Runs what `by` does with one equation of a system on the whole system.
pub(super) fn within(
    story: &mut Story,
    at: usize,
    by: impl FnOnce(&mut Story) -> Result<End, Stuck>,
) -> Result<End, Stuck> {
    let List(joint, lines) = &story.now.kind else {
        return Err(crate::interface::i18n::label(UNKNOWN).into());
    };
    let (id, joint, mut lines) = (story.now.id, *joint, lines.clone());
    let mut own = Story::new(&lines[at], story.style);
    let end = by(&mut own)?;
    for change in own.all {
        lines[at] = change.after;
        story.push(Change {
            after: Node {
                id,
                kind: List(joint, lines.clone()),
            },
            ..change
        });
    }
    Ok(end)
}

pub fn system(story: &mut Story) -> Result<End, Stuck> {
    let style = story.style;
    let names = story.now.letters();
    let [v, w] = [names[0].clone(), names[1].clone()];
    let lines = |story: &Story| match &story.now.kind {
        List(_, lines) => lines.clone(),
        _ => Vec::new(),
    };
    let given = lines(story);
    let mut counts = Vec::new();
    for line in &given {
        let Some(all) = plane(line, &names, style) else {
            return curves::system(story);
        };
        counts.push(all);
    }
    // The easiest letter to get alone: one that is already, or that nothing is multiplied with.
    let mut best: Option<(u8, usize, usize)> = None;
    for (i, all) in counts.iter().enumerate() {
        for (j, name) in [&v, &w].into_iter().enumerate() {
            let sides = given[i].sides().ok_or(crate::interface::i18n::label(UNKNOWN))?;
            let apart = super::alone(sides.1, name) && !sides.2.has(name);
            let effort = match all[j] {
                Q::ZERO => continue,
                _ if apart => 0,
                _ if all[1 - j] == Q::ZERO => 1,
                Q::ONE => 2,
                q if q == Q::ONE.minus() => 3,
                _ => 4,
            };
            if best.is_none_or(|(least, ..)| effort < least) {
                best = Some((effort, i, j));
            }
        }
    }
    let (_, i, j) = best.ok_or(crate::interface::i18n::label(UNKNOWN))?;
    let (own, other) = if j == 0 { (v, w) } else { (w, v) };
    let unknown = |name: &str| Unknown {
        node: Node::var(name),
        name: name.into(),
        times: 1,
    };
    match within(story, i, |story| free(story, &unknown(&own)))? {
        End::Done(_) => {}
        end => return Ok(end),
    }
    replace(story, i, 1 - i, &own)?;
    match within(story, 1 - i, |story| free(story, &unknown(&other)))? {
        End::Done(_) => {}
        End::Never(_) => {
            return Ok(End::Never(
                tr!("solve.equation.no_solution_the_letters_cancelled_out_and_2").into(),
            ));
        }
        End::Always(_) => {
            let why = tr!("solve.equation.both_equations_say_the_same_thing_so");
            return undecided(story, &[i], &[other], why);
        }
    }
    replace(story, 1 - i, i, &other)?;
    within(story, i, |story| {
        story.work_out(
            tr!("solve.equation.work_it_out"),
            tr!("solve.equation.what_is_left_is_plain_arithmetic"),
        )?;
        Ok(End::Done(None))
    })?;
    let mut last = lines(story);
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
        tr!("solve.equation.both_numbers_together_are_the_solution_each"),
    );
    Ok(End::Done(None))
}

/// Puts `value` in the place of a letter, and tells what came from where.
pub(super) fn put(node: &Node, name: &str, value: &Node, groups: &mut Vec<Group>) -> Node {
    if super::alone(node, name) {
        let new = anew(value);
        groups.push(group([node.id], [new.id]));
        return new;
    }
    node.with(&mut |part| put(part, name, value, groups))
}

/// Puts what a letter is, by the equation `from`, into the equation `to`.
pub(super) fn replace(story: &mut Story, from: usize, to: usize, name: &str) -> Result<(), Stuck> {
    let List(_, lines) = &story.now.kind else {
        return Err(crate::interface::i18n::label(UNKNOWN).into());
    };
    let (_, _, value) = lines[from].sides().ok_or(crate::interface::i18n::label(UNKNOWN))?;
    let value = value.clone();
    let mut groups: Vec<Group> = Vec::new();
    let next = put(&lines[to], name, &value, &mut groups);
    let words = tr!(
        "solve.equation.replace_name_with_term",
        name = name,
        term = story.tex(&value)
    );
    within(story, to, |story| {
        story.add(
            next,
            groups,
            words,
            tr!("solve.equation.we_just_found_out_they_are_equal"),
        );
        Ok(End::Done(None))
    })?;
    Ok(())
}
