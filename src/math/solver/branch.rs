//! Equations that come apart into several: absolute values, and a letter that stands for something
//! longer until its values are known.

use super::check::found;
use super::clear::Round;
use super::equation::{SQUARE, answers, either, is_equal, solve};
use super::node::Kind::*;
use super::node::Node;
use super::simplify::{Stuck, anew, simple};
use super::term::Term;
use super::{Change, End, Story, UNKNOWN};
use crate::interface::i18n::label;

/// Solves every equation of a line, any of which may be true, and collects the answers.
pub(super) fn each(story: &mut Story, name: &str) -> Result<End, Stuck> {
    story.deeper()?;
    let style = story.style;
    let apart = |line: &Node| match &line.kind {
        List(_, all) => all.clone(),
        _ => vec![line.clone()],
    };
    let mut slots: Vec<Vec<Node>> = apart(&story.now).into_iter().map(|line| vec![line]).collect();
    let mut last = None;
    for i in 0..slots.len() {
        let mut own = Story::new(&slots[i][0], style);
        own.deep = story.deep;
        let end = solve(&mut own, name)?;
        for change in own.all {
            slots[i] = apart(&change.after);
            story.push(Change {
                after: either(slots.concat(), style),
                ..change
            });
        }
        match end {
            End::Done(_) => {}
            End::Always(_) => return Err(label(UNKNOWN).into()),
            End::Never(why) => {
                slots[i].clear();
                let rest = slots.concat();
                if !rest.is_empty() {
                    let what = tr!("solve.clear.leave_out_what_does_not_fit");
                    story.add(either(rest, style), Vec::new(), what, why.clone());
                }
                last = Some(why);
            }
        }
    }
    let mut values: Vec<Node> = Vec::new();
    for line in slots.concat() {
        for value in found(&line).ok_or(label(UNKNOWN))? {
            if !values.iter().any(|own| own.key() == value.key()) {
                values.push(value);
            }
        }
    }
    if values.is_empty() {
        return Ok(End::Never(last.unwrap_or_else(|| label(SQUARE).into())));
    }
    story.add(
        answers(name, values, style),
        Vec::new(),
        tr!("solve.branch.put_the_answers_together"),
        tr!("solve.branch.each_answer_fits_one"),
    );
    Ok(End::Done(None))
}

/// A letter that is not in use yet.
pub(super) fn fresh(line: &Node) -> String {
    let free = ["t", "u", "z", "w", "k"].into_iter().find(|name| !line.has(name));
    free.unwrap_or("q").into()
}

/// Solves an equation in which the letter `own` stands for `unit`, and then for the letter in that.
pub(super) fn substitute(
    story: &mut Story,
    name: &str,
    unit: &Node,
    own: &str,
    equation: Node,
) -> Result<End, Stuck> {
    story.deeper()?;
    let term = story.tex(unit);
    let what = tr!("solve.branch.write_for", letter = own, term = term);
    story.add(equation, Vec::new(), what, tr!("solve.branch.the_same_everywhere"));
    match solve(story, own)? {
        End::Done(_) => {}
        End::Always(_) => return Err(label(UNKNOWN).into()),
        never => return Ok(never),
    }
    let values = found(&story.now).ok_or(label(UNKNOWN))?;
    let lines = values.into_iter().map(|value| is_equal(anew(unit), value));
    let after = either(lines.collect(), story.style);
    let what = tr!("solve.branch.put_back", term = term, letter = own);
    let why = tr!("solve.branch.we_want_the_letter", letter = own, name = name);
    story.add(after, Vec::new(), what, why);
    each(story, name)
}

/// Puts `to` in the place of everything that is written like `key`.
pub(super) fn put(node: &Node, key: &str, to: &Node) -> Node {
    if node.key() == key {
        anew(to)
    } else {
        node.with(&mut |part| put(part, key, to))
    }
}

/// Pulls out what is in every term, and makes an equation of each factor.
pub(super) fn common(story: &mut Story, name: &str) -> Result<Round, Stuck> {
    let line = story.now.clone();
    let Some((_, left, right)) = line.sides() else {
        return Ok(Round::None);
    };
    if line.letters().len() > 1 {
        return Ok(Round::None);
    }
    let mut terms = left.terms();
    terms.extend(right.terms().iter().map(|term| anew(term).minus()));
    terms.retain(|term| !term.is_zero());
    let Some(mut all) = terms.iter().map(Term::of).collect::<Option<Vec<Term>>>() else {
        return Ok(Round::None);
    };
    let Some(first) = all.first().cloned() else {
        return Ok(Round::None);
    };
    let mut shared: Vec<(Node, i64)> = Vec::new();
    for (base, _) in first.bases.iter().filter(|(base, _)| base.has(name)) {
        let key = base.key();
        let times = |term: &Term| {
            let own = term.bases.iter().find(|(own, _)| own.key() == key);
            own.map_or(0, |(_, times)| *times)
        };
        let least = all.iter().map(times).min().unwrap_or(0);
        if least > 0 {
            shared.push((base.clone(), least));
        }
    }
    for term in &mut all {
        for (base, times) in &shared {
            let key = base.key();
            for (own, count) in &mut term.bases {
                if own.key() == key {
                    *count -= times;
                }
            }
        }
        term.bases.retain(|(_, times)| *times != 0);
    }
    let rest = Node::sum(all.iter().map(Term::node).collect());
    let zero = |node: Node| is_equal(node, Node::whole(0));
    let mut lines: Vec<Node> = shared.iter().map(|(base, _)| zero(anew(base))).collect();
    if rest.has(name) {
        lines.push(zero(anew(&rest)));
    }
    if shared.is_empty() || lines.len() < 2 {
        return Ok(Round::None);
    }
    let front = Term {
        count: super::node::Q::ONE,
        decimal: false,
        bases: shared,
    };
    let front = front.node();
    let factor = story.tex(&front);
    if terms.len() > 1 {
        story.add(
            zero(Node::product(vec![front, rest])),
            Vec::new(),
            tr!("solve.equation.pull_out_the_name", name = factor),
            tr!("solve.equation.every_term_here_contains_name_so_we", name = factor),
        );
    }
    story.add(
        either(lines, story.style),
        Vec::new(),
        tr!("solve.equation.set_each_factor_to_zero"),
        tr!("solve.higher.a_product_is_0"),
    );
    each(story, name).map(Round::End)
}

/// Puts a letter in the place of something that is all there is of the letter that is looked for.
pub(super) fn named(story: &mut Story, name: &str) -> Result<Round, Stuck> {
    fn first(node: &Node, name: &str) -> Option<Node> {
        let whole = match &node.kind {
            Call(..) | Log(..) | Root(..) => node.has(name),
            Pow(_, times) => times.has(name),
            _ => false,
        };
        if whole {
            return Some(node.clone());
        }
        node.parts().into_iter().find_map(|part| first(part, name))
    }
    let line = story.now.clone();
    let (Some((_, left, right)), Some(unit)) = (line.sides(), first(&line, name)) else {
        return Ok(Round::None);
    };
    let key = unit.key();
    // This is what it would come back to.
    let alone = |a: &Node, b: &Node| a.key() == key && !b.has(name);
    if line.letters().len() > 1 || alone(left, right) || alone(right, left) {
        return Ok(Round::None);
    }
    let own = fresh(&line);
    let next = put(&line, &key, &Node::var(&*own));
    if next.has(name) {
        return Ok(Round::None);
    }
    substitute(story, name, &unit, &own, next).map(Round::End)
}

/// What is inside an absolute value is what it is equal to, or the opposite of that.
pub(super) fn absolute(story: &mut Story, name: &str) -> Result<Round, Stuck> {
    let line = story.now.clone();
    let Some((_, left, right)) = line.sides() else {
        return Ok(Round::None);
    };
    if line.letters().len() > 1 {
        return Ok(Round::None);
    }
    let mut sides = [left.terms(), right.terms()];
    let bars = |term: &Node| {
        let mut term = Term::of(term)?;
        let at = term.bases.iter().position(|(base, times)| {
            *times == 1 && matches!(&base.kind, Call("abs", inside) if inside.has(name))
        })?;
        let (base, _) = term.bases.remove(at);
        Some((term, base))
    };
    let place = (0..2).find_map(|home| {
        let at = sides[home].iter().position(|term| bars(term).is_some())?;
        Some((home, at))
    });
    let Some((home, at)) = place else {
        return Ok(Round::None);
    };
    let own = sides[home].remove(at);
    let Some((mut rest, base)) = bars(&own) else {
        return Ok(Round::None);
    };
    let Call(_, inside) = &base.kind else {
        return Ok(Round::None);
    };
    let away = sides[home].iter().map(|term| anew(term).minus());
    let mut far = Node::sum(sides[1 - home].iter().cloned().chain(away).collect());
    if rest.count.top < 0 {
        rest.count = rest.count.minus();
        far = Node::sum(far.terms().into_iter().map(Node::minus).collect());
    }
    let far = simple(&far, story.style)?;
    // The same term with something else in the place of the bars.
    let with = |inside: Node| match rest.node() {
        one if one.plain() == Some(super::node::Q::ONE) => inside,
        one => Node::product(vec![one, inside]),
    };
    story.add(
        is_equal(with(base.clone()), far.clone()),
        Vec::new(),
        tr!("solve.branch.get_the_absolute_value_alone"),
        tr!("solve.branch.then_look_inside"),
    );
    if rest.bases.is_empty() && far.plain().is_some_and(|q| q.top < 0) {
        let why = tr!("solve.branch.a_distance_is_never");
        return Ok(Round::End(End::Never(why.into())));
    }
    let mut lines = vec![is_equal(with((**inside).clone()), far.clone())];
    if !far.is_zero() {
        let turned = Node::sum(far.terms().iter().map(|term| anew(term).minus()).collect());
        lines.push(is_equal(anew(&with((**inside).clone())), turned));
    }
    story.add(
        either(lines, story.style),
        Vec::new(),
        tr!("solve.branch.split_into_two_cases"),
        tr!("solve.branch.the_inside_may_be"),
    );
    each(story, name).map(Round::End)
}
