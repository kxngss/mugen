//! Equations and inequalities in one letter, and two equations in two.

use super::node::Kind::{self, *};
use super::node::{Id, Joint, Node, Q, Sign};
use super::higher::higher;
use super::quadratic::quadratic;
use super::simplify::{Stuck, anew, simple, simplify};
use super::term::{Term, powers};
use super::{End, Story, Style, UNKNOWN, cases, clear, group, mixed, near, ranges};
use super::inequality::inequality;

const NEVER: &str = "No solution. The letters cancelled out and left something false, so no number \
    can work.";
const ALWAYS: &str = "Every number works. The letters cancelled out and left something that is \
    always true.";
const SCALE: &str = "An equation is like a balanced scale: do the same on both sides and it stays \
    balanced.";
pub(super) const SQUARE: &str = "No real solution. A number times itself is never negative.";
pub(super) const LARGE: &str = "The numbers in this get too large for me.";

/// Solves by the rules, and by trying numbers if they lead nowhere.
pub fn solve(story: &mut Story, name: &str) -> Result<End, Stuck> {
    if matches!(story.now.kind, List(..)) {
        return ranges::conditions(story, name);
    }
    if mixed::is_large(&story.now) || mixed::is_imaginary(&story.now) {
        return mixed::equation(story, name);
    }
    let (start, many, deep) = (story.now.clone(), story.all.len(), story.deep);
    let why = match by_rules(story, name) {
        Err(why) if deep == 0 => why,
        end => return end,
    };
    story.now = start;
    story.all.truncate(many);
    story.deep = deep;
    near::search(story, name).ok_or(why)
}

fn by_rules(story: &mut Story, name: &str) -> Result<End, Stuck> {
    let problem = story.now.clone();
    let even = matches!(problem.sides(), Some((Sign::Equal, ..)));
    if !even && problem.letters().len() == 1 && clear::hidden(&problem, name) {
        return inequality(story, name);
    }
    let mut cleared = false;
    for _ in 0..12 {
        let end = match clear::step(story, name)? {
            clear::Round::Done => {
                cleared = true;
                continue;
            }
            clear::Round::None if !cleared => return open(story, name),
            clear::Round::None => open(story, name)?,
            clear::Round::End(end) => end,
        };
        return clear::sift(story, name, &problem, end);
    }
    Err(crate::interface::i18n::label(UNKNOWN).into())
}

/// The same where the letter is only in sums, products and powers.
fn open(story: &mut Story, name: &str) -> Result<End, Stuck> {
    let (sign, left, right) = story.now.sides().ok_or(crate::interface::i18n::label(UNKNOWN))?;
    let all = powers(left, name).zip(powers(right, name));
    if let Some((mut all, other)) = all {
        all.resize(all.len().max(other.len()), Q::ZERO);
        for (own, more) in all.iter_mut().zip(other) {
            *own = own.plus(more.minus()).ok_or(crate::interface::i18n::label(LARGE))?;
        }
        while all.len() > 1 && all.last() == Some(&Q::ZERO) {
            all.pop();
        }
        match all.len() {
            0..3 => {}
            3 if sign == Sign::Equal => return quadratic(story, name, [all[2], all[1], all[0]]),
            _ if sign == Sign::Equal => return higher(story, name, &all),
            _ => return inequality(story, name),
        }
    }
    let unknown = Unknown {
        node: Node::var(name),
        name: name.into(),
        times: 1,
    };
    free(story, &unknown)
}

/// What is to stand alone in the end: a letter, or its square.
pub(super) struct Unknown {
    pub(super) node: Node,
    pub name: String,
    pub(super) times: i64,
}

impl Unknown {
    /// The base that is counted, and what comes with it. Nothing if the letter does more than that.
    fn split(&self, node: &Node) -> Option<(Term, Term)> {
        let term = Term::of(node)?;
        let base = match &self.node.kind {
            Pow(base, _) => base.key(),
            _ => self.node.key(),
        };
        let (own, rest): (Vec<_>, Vec<_>) = term
            .bases
            .iter()
            .cloned()
            .partition(|(node, _)| node.key() == base);
        let clean = !rest.iter().any(|(node, _)| node.has(&self.name));
        let one = Term {
            count: Q::ONE,
            bases: own,
            decimal: false,
        };
        let rest = Term {
            bases: rest,
            ..term
        };
        (clean
            && one
                .bases
                .first()
                .is_some_and(|(_, times)| *times == self.times))
        .then_some((one, rest))
    }

    /// The unknown as it is in a term already, so that it stays the same thing.
    fn inside(&self, node: &Node) -> Node {
        fn find(node: &Node, key: &str) -> Option<Node> {
            if node.key() == key {
                return Some(node.clone());
            }
            node.parts().into_iter().find_map(|part| find(part, key))
        }
        find(node, &self.node.key()).unwrap_or_else(|| anew(&self.node))
    }
}

fn told(story: &Story, term: &Node) -> String {
    let words = story.tex(term);
    if matches!(term.kind, Neg(_)) {
        words
    } else {
        format!("+{words}")
    }
}

/// A side of an equation again, without zeros.
fn side(terms: Vec<Node>) -> Node {
    Node::sum(terms.into_iter().filter(|term| !term.is_zero()).collect())
}

/// Puts two sides in place, the `home` one being where the unknown is.
pub(super) fn placed(line: &Node, sign: Sign, home: usize, near: Node, far: Node) -> Node {
    let (left, right) = if home == 0 { (near, far) } else { (far, near) };
    Node {
        id: line.id,
        kind: Kind::Rel(sign, Box::new(left), Box::new(right)),
    }
}

/// Gets the unknown alone on one side.
pub(super) fn free(story: &mut Story, unknown: &Unknown) -> Result<End, Stuck> {
    let name = unknown.name.as_str();
    story.simplify()?;
    let (sign, left, right) = story.now.sides().ok_or(crate::interface::i18n::label(UNKNOWN))?;
    // It stays on the side it is on, and goes left if it is on both.
    let home = usize::from(right.has(name) && !left.has(name));
    if ![left, right].iter().all(|side| {
        let mut terms = side.terms().into_iter();
        terms.all(|term| !term.has(name) || bounded(&term, name))
    }) {
        return Err(crate::interface::i18n::label(UNKNOWN).into());
    }
    match story.style {
        Style::European => cross(story, name, sign, home)?,
        Style::American => balance(story, name, sign, home)?,
    }
    let (sign, left, right) = story.now.sides().ok_or(crate::interface::i18n::label(UNKNOWN))?;
    let [near, far] = if home == 0 {
        [left, right]
    } else {
        [right, left]
    };
    if !near.has(name) && !far.has(name) {
        if !story.now.letters().is_empty() {
            return Err(tr!(
                "solve.equation.the_name_cancels_out_here_so_there",
                name = name
            ));
        }
        let none = |_: &str| None;
        return Ok(match super::check::holds(&story.now, &none) {
            Some(true) => End::Always(crate::interface::i18n::label(ALWAYS).into()),
            Some(false) => End::Never(crate::interface::i18n::label(NEVER).into()),
            None => return Err(crate::interface::i18n::label(UNKNOWN).into()),
        });
    }
    // Several terms with it, each with another letter: it can be pulled out in front.
    if let Add(terms) = &near.kind {
        let counts: Option<Vec<Node>> = terms
            .iter()
            .map(|term| unknown.split(term).map(|(_, rest)| rest.node()))
            .collect();
        let counts = counts.ok_or(crate::interface::i18n::label(UNKNOWN))?;
        let own = unknown.inside(&terms[0]);
        let next = Node::product(vec![own, Node::sum(counts)]);
        let after = placed(&story.now, sign, home, next, far.clone());
        story.add(
            after,
            Vec::new(),
            tr!("solve.equation.pull_out_the_name", name = name),
            tr!(
                "solve.equation.every_term_here_contains_name_so_we",
                name = name
            ),
        );
    }
    let (sign, left, right) = story.now.sides().ok_or(crate::interface::i18n::label(UNKNOWN))?;
    let [near, far] = if home == 0 { [left, right] } else { [right, left] };
    let count = pulled(near, unknown).or_else(|| unknown.split(near).map(|(_, rest)| rest));
    if sign != Sign::Equal
        && unknown.times == 1
        && let Some(count) = count.filter(|count| !count.bases.is_empty())
        && !count.node().letters().is_empty()
    {
        let mut sign = if home == 0 { sign } else { sign.turned() };
        let (mut count, mut far) = (count, far.clone());
        // `-ax < 1` has the same cases as `ax > -1`, which are easier to read.
        if count.count.top < 0 {
            count = count.with(count.count.minus());
            far = simple(&Node::sum(far.terms().into_iter().map(Node::minus).collect()), story.style)?;
            sign = sign.turned();
        }
        return cases::cases(story, name, sign, count.node(), far);
    }
    let note = alone(story, unknown, home)?;
    if home == 1 {
        let (sign, left, right) = story.now.sides().ok_or(crate::interface::i18n::label(UNKNOWN))?;
        let after = Node {
            id: story.now.id,
            kind: Kind::Rel(
                sign.turned(),
                Box::new(right.clone()),
                Box::new(left.clone()),
            ),
        };
        let why = if sign == Sign::Equal {
            tr!("solve.equation.both_sides_are_equal_so_it_does")
        } else {
            tr!("solve.equation.the_sign_turns_around_with_them_so")
        };
        story.add(after, Vec::new(), tr!("solve.equation.swap_the_sides"), why);
    }
    Ok(End::Done(note))
}

/// Whether the letter only does what can be undone here: being multiplied, and nothing below a bar.
fn bounded(term: &Node, name: &str) -> bool {
    Term::of(term)
        .and_then(|term| term.degree(name))
        .is_some_and(|times| times > 0)
        || matches!(&term.kind, Add(_))
        || Term::of(term).is_some_and(|term| {
            let own = |(base, times): &(Node, i64)| !base.has(name) || *times > 0;
            term.bases.iter().all(own) && powers(&term.node(), name).is_some()
        })
}

/// Moves everything over the equals sign at once, which turns its sign: 3x+5=20 becomes 3x=20-5.
fn cross(story: &mut Story, name: &str, sign: Sign, home: usize) -> Result<(), Stuck> {
    let (_, left, right) = story.now.sides().ok_or(crate::interface::i18n::label(UNKNOWN))?;
    let sides = if home == 0 {
        [left, right]
    } else {
        [right, left]
    };
    let terms = |side: &Node| side.terms().into_iter().filter(|term| !term.is_zero());
    let (mut near, leaving): (Vec<Node>, Vec<Node>) =
        terms(sides[0]).partition(|term| term.has(name));
    let (coming, mut far): (Vec<Node>, Vec<Node>) =
        terms(sides[1]).partition(|term| term.has(name));
    if coming.is_empty() && leaving.is_empty() {
        return Ok(());
    }
    let mut pairs: Vec<(Node, Node)> = Vec::new();
    for (all, to) in [(coming, &mut near), (leaving, &mut far)] {
        for term in all {
            // The other sign makes it something new, even though it looks the same.
            let next = anew(&term).minus();
            to.push(next.clone());
            pairs.push((term, next));
        }
    }
    let groups = pairs.iter().map(|(a, b)| group([a.id], [b.id])).collect();
    let after = placed(&story.now, sign, home, side(near), side(far));
    let changes: Vec<String> = pairs
        .iter()
        .map(|(a, b)| {
            tr!(
                "solve.becomes",
                before = told(story, a),
                after = told(story, b)
            )
        })
        .collect();
    let first = &pairs[0].0;
    let (example, verb) = match &first.kind {
        Neg(a) => (story.tex(a), tr!("solve.adding")),
        _ => (story.tex(first), tr!("solve.subtracting")),
    };
    let what = if pairs.len() == 1 {
        tr!(
            "solve.equation.move_term_to_the_other_side",
            term = told(story, first)
        )
    } else {
        tr!(
            "solve.equation.terms_with_name_on_one_side_everything",
            name = name
        )
    };
    let why = tr!(
        "solve.equation.what_crosses_over_changes_sign_term_it",
        term = changes.join(", "),
        verb = verb,
        example = example
    );
    story.hop(after, groups, what, why);
    story.work_out(
        tr!("solve.equation.add_up_what_belongs_together"),
        tr!("solve.equation.letters_go_with_letters_numbers_with_numbers"),
    )
}

/// Adds or subtracts the same on both sides, one thing after the other, until the letter is on one
/// side and everything else on the other.
fn balance(story: &mut Story, name: &str, sign: Sign, home: usize) -> Result<(), Stuck> {
    for _ in 0..20 {
        let (_, left, right) = story.now.sides().ok_or(crate::interface::i18n::label(UNKNOWN))?;
        let sides = if home == 0 {
            [left, right]
        } else {
            [right, left]
        };
        let stray = |side: &Node, own: bool| {
            let mut terms = side.terms().into_iter();
            terms.find(|term| !term.is_zero() && term.has(name) == own)
        };
        let Some(term) = stray(sides[1], true).or_else(|| stray(sides[0], false)) else {
            return Ok(());
        };
        let [here, there] = [anew(&term).minus(), anew(&term).minus()];
        let ids = [here.id, there.id];
        let more =
            |side: &Node, one: Node| Node::sum(side.terms().into_iter().chain([one]).collect());
        let after = placed(
            &story.now,
            sign,
            home,
            more(sides[0], here),
            more(sides[1], there),
        );
        let (what, why) = match &term.kind {
            Neg(a) => {
                let own = story.tex(a);
                (
                    tr!("solve.equation.add_own_to_both_sides", own = own),
                    tr!(
                        "solve.equation.own_is_being_taken_away_and_adding",
                        own = own,
                        SCALE = crate::interface::i18n::label(SCALE)
                    ),
                )
            }
            _ => {
                let own = story.tex(&term);
                (
                    tr!("solve.equation.subtract_own_from_both_sides", own = own),
                    tr!(
                        "solve.equation.own_is_in_the_way_and_subtracting",
                        own = own,
                        SCALE = crate::interface::i18n::label(SCALE)
                    ),
                )
            }
        };
        story.add(after, ids.map(|id| group([], [id])).into(), what, why);
        story.work_out(
            tr!("solve.equation.work_out_both_sides"),
            tr!("solve.equation.the_opposites_cancel_to_nothing_which_is"),
        )?;
    }
    Err(crate::interface::i18n::label(UNKNOWN).into())
}

/// Takes away what the unknown is multiplied and divided by. Tells what has to be kept in mind.
pub(super) fn alone(story: &mut Story, unknown: &Unknown, home: usize) -> Result<Option<String>, Stuck> {
    let european = story.style == Style::European;
    let mut note = None;
    for _ in 0..6 {
        let (sign, left, right) = story.now.sides().ok_or(crate::interface::i18n::label(UNKNOWN))?;
        let [near, far] = if home == 0 {
            [left, right]
        } else {
            [right, left]
        };
        let (near, far) = (near.clone(), far.clone());
        let one = pulled(&near, unknown);
        let Some(count) = one.or_else(|| unknown.split(&near).map(|(_, rest)| rest)) else {
            return Err(crate::interface::i18n::label(UNKNOWN).into());
        };
        if count.count == Q::ONE && count.bases.is_empty() {
            return Ok(note);
        }
        // What stands below comes over first.
        let ends = count.decimal && count.count.ends();
        let mut low = Term {
            count: Q::whole(if ends { 1 } else { count.count.low }),
            decimal: false,
            bases: Vec::new(),
        };
        low.bases = (count.bases.iter())
            .filter(|(_, times)| *times < 0)
            .map(|(base, times)| (base.clone(), -times))
            .collect();
        if low.count != Q::ONE || !low.bases.is_empty() {
            let by = low.node();
            let factor = story.tex(&by);
            let why = tr!(
                "solve.equation.here_it_divides_so_over_there_it",
                factor = factor
            );
            if european {
                let mut rest = count.with(
                    count
                        .count
                        .times(low.count)
                        .ok_or(crate::interface::i18n::label(LARGE))?,
                );
                rest.bases.retain(|(_, times)| *times > 0);
                let own = unknown.inside(&near);
                let plain = Q {
                    top: rest.count.top.abs(),
                    ..rest.count
                };
                let size = rest.with(plain);
                let above = above(&near).unwrap_or_else(|| {
                    if size.count == Q::ONE && size.bases.is_empty() {
                        own
                    } else {
                        Node::product(vec![size.node(), own])
                    }
                });
                let next = if rest.count.top < 0 {
                    above.minus()
                } else {
                    above
                };
                let times = Node::product(vec![far, by.clone()]);
                let from = below(&near).map_or_else(Vec::new, |id| vec![id]);
                let groups = vec![group(from, [by.id])];
                let after = placed(&story.now, sign, home, next, times);
                let what = tr!(
                    "solve.equation.move_the_factor_to_the_other_side",
                    factor = factor
                );
                story.hop(after, groups, what, why);
                story.work_out(
                    tr!("solve.equation.work_it_out"),
                    tr!("solve.equation.what_is_left_is_plain_arithmetic"),
                )?;
            } else {
                let copies = [by.clone(), anew(&by)];
                let groups = copies.iter().map(|one| group([], [one.id])).collect();
                let [a, b] = copies;
                let after = placed(
                    &story.now,
                    sign,
                    home,
                    Node::product(vec![a, near]),
                    Node::product(vec![b, far]),
                );
                let what = tr!(
                    "solve.equation.multiply_both_sides_by_factor",
                    factor = factor
                );
                let why = tr!(
                    "solve.equation.this_undoes_the_fraction_next_to_the",
                    SCALE = crate::interface::i18n::label(SCALE)
                );
                story.add(after, groups, what, why);
                let why = tr!("solve.equation.the_fraction_cancels_so_only_what_was");
                story.work_out(tr!("solve.equation.work_out_both_sides"), why)?;
            }
            if !by.letters().is_empty() {
                note = Some(kept(&story.tex(&by)));
            }
            continue;
        }
        let by = count.node();
        let factor = story.tex(&by);
        let known = by.value(&|_| None);
        let turns = sign != Sign::Equal && known.is_some_and(|value| value < 0.0);
        if sign != Sign::Equal && known.is_none() {
            return Err(tr!(
                "solve.equation.i_can_t_tell_which_way_the",
                factor = factor
            ));
        }
        let next = if turns { sign.turned() } else { sign };
        let flip = if turns {
            tr!("solve.equation.dividing_by_a_negative_also_turns_the")
        } else {
            ""
        };
        let own = unknown.inside(&near);
        if european && count.count == Q::ONE.minus() && count.bases.is_empty() {
            let turned = Node::sum(far.terms().into_iter().map(Node::minus).collect());
            let far = simple(&turned, story.style)?;
            let after = placed(&story.now, next, home, own, far);
            let why = tr!(
                "solve.equation.if_the_opposites_are_equal_the_numbers",
                flip = flip
            );
            story.add(
                after,
                Vec::new(),
                tr!("solve.equation.change_the_sign_on_both_sides"),
                why,
            );
            continue;
        }
        if european {
            let from = beside(&near, &own);
            let after = placed(&story.now, next, home, own, Node::over(far, by.clone()));
            let what = tr!(
                "solve.equation.move_the_factor_to_the_other_side_2",
                factor = factor
            );
            let why = tr!(
                "solve.equation.here_it_multiplies_so_over_there_it",
                factor = factor,
                flip = flip
            );
            story.hop(after, vec![group(from, [by.id])], what, why);
            story.work_out(
                tr!("solve.equation.work_it_out"),
                tr!("solve.equation.what_is_left_is_plain_arithmetic"),
            )?;
        } else {
            let copies = [by.clone(), anew(&by)];
            let groups = copies.iter().map(|one| group([], [one.id])).collect();
            let [a, b] = copies;
            let after = placed(
                &story.now,
                next,
                home,
                Node::over(near, a),
                Node::over(far, b),
            );
            let what = tr!(
                "solve.equation.divide_both_sides_by_factor",
                factor = factor
            );
            let why = tr!(
                "solve.equation.the_letter_is_multiplied_by_factor_and",
                factor = factor,
                SCALE = crate::interface::i18n::label(SCALE),
                flip = flip
            );
            story.add(after, groups, what, why);
            let why = tr!("solve.equation.a_number_divided_by_itself_is_1");
            divided(story, home, own, why)?;
        }
        if !by.letters().is_empty() {
            note = Some(kept(&factor));
        }
    }
    Err(crate::interface::i18n::label(UNKNOWN).into())
}

fn kept(factor: &str) -> String {
    tr!(
        "solve.equation.this_works_as_long_as_factor_is",
        factor = factor
    )
}

/// Works out both sides after a division, where the unknown is all that is left on one of them.
fn divided(story: &mut Story, home: usize, own: Node, why: &str) -> Result<(), Stuck> {
    let (sign, left, right) = story.now.sides().ok_or(crate::interface::i18n::label(UNKNOWN))?;
    let [near, far] = if home == 0 {
        [left, right]
    } else {
        [right, left]
    };
    let changes = simplify(far, story.style)?;
    let long = changes.iter().any(|change| change.long);
    let last = changes.last().map_or(far, |change| &change.after).clone();
    let mut groups = vec![group([near.id], [own.id])];
    if long {
        let after = placed(&story.now, sign, home, own, far.clone());
        story.add(
            after,
            groups,
            tr!("solve.equation.work_out_both_sides"),
            why,
        );
        return story.simplify();
    }
    if last.id != far.id {
        groups.push(group([far.id], [last.id]));
    }
    let after = placed(&story.now, sign, home, own, last);
    story.add(
        after,
        groups,
        tr!("solve.equation.work_out_both_sides"),
        why,
    );
    Ok(())
}

/// What is in the brackets of `x(a+b)`.
fn pulled(near: &Node, unknown: &Unknown) -> Option<Term> {
    let Mul(factors) = &near.kind else {
        return None;
    };
    let [own, rest] = &factors[..] else {
        return None;
    };
    let fits = own.key() == unknown.node.key() && matches!(rest.kind, Add(_));
    (fits && !rest.has(&unknown.name)).then(|| Term {
        count: Q::ONE,
        decimal: false,
        bases: vec![(rest.clone(), 1)],
    })
}

/// The top of a fraction, without its minus.
fn above(node: &Node) -> Option<Node> {
    match &node.kind {
        Neg(a) => above(a),
        Div(top, _) if !matches!(top.kind, Neg(_)) => Some((**top).clone()),
        _ => None,
    }
}

fn below(node: &Node) -> Option<Id> {
    match &node.kind {
        Neg(a) => below(a),
        Div(_, low) => Some(low.id),
        Mul(all) => all.iter().find_map(below),
        _ => None,
    }
}

/// Everything next to the unknown in a product.
fn beside(node: &Node, own: &Node) -> Vec<Id> {
    match &node.kind {
        Neg(a) => beside(a, own),
        Mul(all) => {
            let others = all.iter().filter(|one| one.id != own.id);
            others.map(|one| one.id).collect()
        }
        _ => Vec::new(),
    }
}

// ---------- squares ----------

pub(super) fn whole(n: i128) -> Node {
    Node::whole(n)
}

pub(super) fn is_equal(left: Node, right: Node) -> Node {
    Node::rel(Sign::Equal, left, right)
}

pub(super) fn is(name: &str, value: Node) -> Node {
    Node::rel(Sign::Equal, Node::var(name), value)
}

/// The letter for both answers at once, and for each.
pub(super) fn both(name: &str, style: Style) -> String {
    match style {
        Style::European => format!("{name}_{{1,2}}"),
        Style::American => name.into(),
    }
}

/// `x₁ = …; x₂ = …`, or `x = … or x = …`. One alone is only `x = …`.
pub(super) fn answers(
    name: &str,
    values: impl IntoIterator<Item = Node>,
    style: Style,
) -> Node {
    let mut values: Vec<Node> = values.into_iter().collect();
    if values.len() == 1 {
        return is(name, values.remove(0));
    }
    let lines = values
        .into_iter()
        .enumerate()
        .map(|(i, value)| match style {
            Style::European => is(&format!("{name}_{{{}}}", i + 1), value),
            Style::American => is(name, value),
        });
    either(lines.collect(), style)
}

/// Equations of which one has to be true, on one line.
pub(super) fn either(mut lines: Vec<Node>, style: Style) -> Node {
    if lines.len() == 1 {
        return lines.remove(0);
    }
    let joint = match style {
        Style::European => Joint::Items,
        Style::American => Joint::Or,
    };
    Node::new(List(joint, lines))
}
