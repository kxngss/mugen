//! Equations with the letter below a bar, under a root or inside a function: clears those away one
//! by one, and leaves out the answers that fit only what came of it.

use super::branch::{absolute, common, named};
use super::check::{found, holds, poles};
use super::equation::{LARGE, answers, is, placed};
use super::exponents::{exponents, logarithms};
use super::higher::factored;
use super::node::Kind::*;
use super::node::{Node, Q, Sign, lcm};
use super::simplify::{Stuck, anew, simple};
use super::term::Term;
use super::waves::waves;
use super::write::decimal;
use super::{End, Story, UNKNOWN};
use crate::interface::i18n::label;

/// Things that are multiplied, and how often.
type Powers = Vec<(Node, i64)>;

fn below(node: &Node, name: &str) -> bool {
    match &node.kind {
        Div(_, low) | Ratio(_, low) => low.has(name),
        Pow(base, times) => base.has(name) && times.plain().is_some_and(|q| q.top < 0),
        _ => false,
    }
}

fn rooted(node: &Node, name: &str) -> bool {
    matches!(&node.kind, Root(inside, _) if inside.has(name))
}

/// Whether the letter is somewhere that sums, products and powers do not get it out of.
pub(super) fn hidden(line: &Node, name: &str) -> bool {
    line.any(&|node| {
        below(node, name)
            || match &node.kind {
                Root(..) | Call(..) | Log(..) | Choose(..) => node.has(name),
                Pow(_, times) => times.has(name),
                _ => false,
            }
    })
}

/// What came of looking for something to clear away.
pub(super) enum Round {
    /// There was nothing.
    None,
    /// It is gone, and there may be more.
    Done,
    /// That was all of it already.
    End(End),
}

/// Takes the letter out of whatever it is hidden in, one thing at a time.
pub(super) fn step(story: &mut Story, name: &str) -> Result<Round, Stuck> {
    let hidden = |line: &Node| hidden(line, name);
    if !matches!(story.now.sides(), Some((Sign::Equal, ..))) || !hidden(&story.now) {
        return Ok(Round::None);
    }
    // Often it only has to be made shorter.
    if simple(&story.now, story.style).is_ok_and(|short| !hidden(&short)) {
        story.simplify()?;
        return Ok(Round::Done);
    }
    if story.now.any(&|node| below(node, name)) && fractions(story, name)?
        || story.now.any(&|node| rooted(node, name)) && roots(story, name)?
    {
        return Ok(Round::Done);
    }
    for by in [absolute, logarithms, waves, exponents] {
        match by(story, name)? {
            Round::None => {}
            round => return Ok(round),
        }
    }
    let before = story.now.key();
    story.simplify()?;
    if story.now.key() != before {
        return Ok(Round::Done);
    }
    for by in [named, common] {
        match by(story, name)? {
            Round::None => {}
            round => return Ok(round),
        }
    }
    Err(label(UNKNOWN).into())
}

fn count_of(all: &Powers, base: &Node) -> i64 {
    let key = base.key();
    let own = all.iter().find(|(own, _)| own.key() == key);
    own.map_or(0, |(_, times)| *times)
}

fn set(all: &mut Powers, base: Node, times: i64) {
    let key = base.key();
    match all.iter_mut().find(|(own, _)| own.key() == key) {
        Some((_, own)) => *own = times,
        None => all.push((base, times)),
    }
}

/// Multiplies both sides by the smallest thing that every bottom goes into.
fn fractions(story: &mut Story, name: &str) -> Result<bool, Stuck> {
    let large = || label(LARGE);
    let line = story.now.clone();
    let Some((sign, left, right)) = line.sides() else {
        return Ok(false);
    };
    let mut common = Powers::new();
    let mut scale = 1;
    // What is above in every term, and the factors of what is below.
    let mut sides: [Vec<(Term, Powers)>; 2] = [Vec::new(), Vec::new()];
    for (own, side) in sides.iter_mut().zip([left, right]) {
        for node in side.terms() {
            let mut above = Term::of(&node).ok_or_else(large)?;
            let (up, down): (Powers, Powers) =
                (above.bases.into_iter()).partition(|(_, times)| *times > 0);
            above.bases = up;
            let mut low = Powers::new();
            for (base, times) in down {
                let split = base.has(name).then(|| factored(&base, name)).flatten();
                let (count, parts) = split.unwrap_or_else(|| (Q::ONE, vec![(base, 1)]));
                let count = count.power(times).and_then(|by| above.count.times(by));
                above.count = count.ok_or_else(large)?;
                for (part, own) in parts {
                    let all = count_of(&low, &part) - own * times;
                    set(&mut low, part, all);
                }
            }
            if !(above.decimal && above.count.ends()) {
                scale = lcm(scale, above.count.low);
            }
            if scale > 1_000_000 {
                return Err(large().into());
            }
            for (base, times) in &low {
                let most = count_of(&common, base).max(*times);
                set(&mut common, base.clone(), most);
            }
            own.push((above, low));
        }
    }
    if !common.iter().any(|(base, _)| base.has(name)) {
        return Ok(false);
    }
    // Every use of a factor is a thing of its own.
    let term = |count: i128, bases: Powers| Term {
        count: Q::whole(count),
        decimal: false,
        bases: (bases.iter().map(|(base, times)| (anew(base), *times))).collect(),
    };
    let mut next = Vec::new();
    for side in &sides {
        let mut terms = Vec::new();
        for (above, low) in side {
            let missing = common
                .iter()
                .map(|(base, times)| (base.clone(), times - count_of(low, base)))
                .filter(|(_, times)| *times > 0);
            let product = above.times(&term(scale, missing.collect()));
            let product = product.ok_or_else(large)?.node();
            // A sum with nothing before it needs no brackets.
            terms.extend(product.terms());
        }
        terms.retain(|term| !term.is_zero());
        next.push(Node::sum(terms));
    }
    let by = term(scale, common).node();
    let [near, far] = [next[0].clone(), next[1].clone()];
    // A product that is nothing says more than what it is multiplied out.
    let product = |a: &Node, b: &Node| a.is_zero() && matches!(b.kind, Mul(_));
    let done = product(&near, &far) || product(&far, &near);
    let what = tr!(
        "solve.equation.multiply_both_sides_by_factor",
        factor = story.tex(&by)
    );
    story.add(
        placed(&line, sign, 0, near, far),
        Vec::new(),
        what,
        tr!("solve.clear.every_bottom_goes_into_it"),
    );
    if !done {
        story.work_out(
            tr!("solve.equation.work_out_both_sides"),
            tr!("solve.equation.the_fraction_cancels_so_only_what_was"),
        )?;
    }
    Ok(true)
}

/// Gets a root alone on one side, or undoes it if it is.
fn roots(story: &mut Story, name: &str) -> Result<bool, Stuck> {
    // Whether a root with several letters fits depends on all of them.
    if story.now.letters().len() > 1 {
        return Ok(false);
    }
    let line = story.now.clone();
    let Some((sign, left, right)) = line.sides() else {
        return Ok(false);
    };
    let has = |node: &Node| node.any(&|part| rooted(part, name));
    // Which root it is, if the term is a product with nothing but simple ones.
    let index = |term: &Node| {
        let mut own = None;
        for (base, times) in Term::of(term)?.bases {
            match &base.kind {
                Root(inside, index) if inside.has(name) && times == 1 => own = Some(*index),
                _ if has(&base) => return None,
                _ => {}
            }
        }
        own
    };
    let sides = [left, right].map(|side| {
        let terms = side.terms().into_iter();
        terms.filter(|term| !term.is_zero()).collect::<Vec<_>>()
    });
    let mut all = sides.iter().flatten().filter(|term| has(term));
    if all.any(|term| index(term).is_none()) {
        return Ok(false);
    }
    for side in &sides {
        let [one] = &side[..] else { continue };
        let Some(index) = index(one) else { continue };
        let raised = |side: &Node| Node::power(side.clone(), Node::whole(index.into()));
        let what = match index {
            2 => tr!("solve.clear.square_both_sides").to_owned(),
            _ => tr!("solve.clear.raise_both_sides", power = index),
        };
        story.add(
            placed(&line, sign, 0, raised(left), raised(right)),
            Vec::new(),
            what,
            tr!("solve.clear.a_power_undoes_a_root_but"),
        );
        story.work_out(
            tr!("solve.equation.work_out_both_sides"),
            tr!("solve.simplify.the_root_asks_which_number_gives_this"),
        )?;
        return Ok(true);
    }
    let home = usize::from(!sides[0].iter().any(has));
    let mut near = sides[home].clone();
    let Some(at) = near.iter().position(has) else {
        return Ok(false);
    };
    let mut own = near.remove(at);
    let moved = near.iter().map(|term| anew(term).minus());
    let mut far: Vec<Node> = sides[1 - home].iter().cloned().chain(moved).collect();
    if matches!(own.kind, Neg(_)) {
        own = own.minus();
        far = far.into_iter().map(Node::minus).collect();
    }
    story.add(
        placed(&line, sign, home, own, Node::sum(far)),
        Vec::new(),
        tr!("solve.clear.get_the_root_alone"),
        tr!("solve.clear.then_a_power_can_undo_it"),
    );
    story.work_out(
        tr!("solve.equation.add_up_what_belongs_together"),
        tr!("solve.equation.letters_go_with_letters_numbers_with_numbers"),
    )?;
    Ok(true)
}

pub(super) enum Fit {
    Yes,
    No,
    /// One side has no value there.
    Nowhere,
    /// It would divide by zero.
    Zero,
}

/// Whether a number solves the problem. Nothing if it is too close to tell.
pub(super) fn fit(problem: &Node, name: &str, x: f64) -> Option<Fit> {
    let of = |own: &str| (own == name).then_some(x);
    if poles(problem, &of) {
        return Some(Fit::Zero);
    }
    // Where a root begins, rounding decides whether it has a value.
    if problem.any(&|node| match &node.kind {
        Root(inside, index) => {
            let value = inside.value(&of);
            *index % 2 == 0 && value.is_some_and(|value| value < 0.0 && value > -1e-9)
        }
        _ => false,
    }) {
        return None;
    }
    Some(match holds(problem, &of) {
        Some(true) => Fit::Yes,
        Some(false) => Fit::No,
        None => Fit::Nowhere,
    })
}

/// Leaves out the answers that do not fit what was given. Multiplying by something with the letter
/// in it and raising to a power both let in more than there were.
pub(super) fn sift(
    story: &mut Story,
    name: &str,
    problem: &Node,
    end: End,
) -> Result<End, Stuck> {
    let note = match end {
        End::Done(note) => note,
        End::Always(_) => {
            return Ok(End::Always(
                tr!("solve.clear.every_number_works_where").into(),
            ));
        }
        End::Never(why) => return Ok(End::Never(why)),
    };
    if problem.letters().len() > 1 {
        return Ok(End::Done(note));
    }
    let mut kept = Vec::new();
    let mut reasons = Vec::new();
    // What the answers are roughly, if they are more than numbers.
    let mut about = Vec::new();
    let mut turning = None;
    for value in found(&story.now).ok_or(label(UNKNOWN))? {
        // An angle comes again after every round, and so there is a letter in it for how many.
        let again = value.letters().pop();
        let at = |round: i32| value.value(&|_| again.is_some().then_some(f64::from(round)));
        let x = at(0).ok_or(label(UNKNOWN))?;
        let answer = story.tex(&is(name, value.clone()));
        let rounds = if again.is_some() { -4..=4 } else { 0..=0 };
        let all = rounds.map(|round| fit(problem, name, at(round)?));
        let mut all = all.collect::<Option<Vec<Fit>>>().ok_or(label(UNKNOWN))?;
        let fits = all.iter().filter(|own| matches!(own, Fit::Yes)).count();
        if fits > 0 && fits < all.len() {
            return Err(label(UNKNOWN).into());
        }
        reasons.push(match all.remove(0) {
            Fit::Yes => {
                let near = Q::new((x * 1000.0).round() as i128, 1000);
                if let Some(letter) = again {
                    turning = Some(tr!("solve.waves.any_whole_number", letter = letter));
                } else if let (None, Some(near)) = (value.plain(), near) {
                    about.push(format!(r"${name}\approx {}$", decimal(near, story.style)));
                }
                kept.push(value);
                continue;
            }
            Fit::No => tr!("solve.clear.answer_does_not_fit", answer = answer),
            Fit::Nowhere => tr!("solve.clear.answer_has_no_value", answer = answer),
            Fit::Zero => tr!("solve.clear.answer_would_divide_by_0", answer = answer),
        });
    }
    let about = (!about.is_empty())
        .then(|| tr!("solve.clear.that_is_about", answers = about.join(", ")));
    let about = turning.or(about);
    if reasons.is_empty() {
        return Ok(End::Done(note.or(about)));
    }
    let why = reasons.join(" ");
    if kept.is_empty() {
        return Ok(End::Never(tr!("solve.clear.no_solution_why", why = why)));
    }
    let after = answers(name, kept, story.style);
    story.add(
        after,
        Vec::new(),
        tr!("solve.clear.leave_out_what_does_not_fit"),
        why,
    );
    Ok(End::Done(about))
}
