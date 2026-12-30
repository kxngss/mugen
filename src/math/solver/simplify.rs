//! Making something shorter without changing its value, one small step at a time and from the
//! inside out, the way it is done on paper.

use super::counting::{cancel, count};
use super::exponents::{exponent, logged};
use super::node::{Id, Kind::*, Node, Q, lcm};
use super::term::{Term, powers, sum};
use super::waves::exact;
use super::write::tex;
use super::{Change, Group, Style, group};

/// Something that cannot be done with numbers, in words.
pub type Stuck = String;

const ZERO_BELOW: &str = "There is a division by zero in it, and that has no answer.";
const LARGE: &str = "The numbers in this get too large for me.";
/// The terms a sum has at most.
const MOST: usize = 40;

/// One thing that happens to a part of a line.
pub struct Move {
    pub to: Node,
    pub groups: Vec<Group>,
    pub what: String,
    pub why: String,
    /// Whether it is worth a line of its own even where others are left out.
    pub long: bool,
    /// Its terms go into the sum around it.
    pub splice: bool,
}

impl Move {
    pub(super) fn new(to: Node, groups: Vec<Group>, what: impl Into<String>, why: impl Into<String>) -> Self {
        Self {
            to,
            groups,
            what: what.into(),
            why: why.into(),
            long: false,
            splice: false,
        }
    }

    fn spliced(self) -> Self {
        Self {
            splice: true,
            ..self
        }
    }

    pub(super) fn whole(from: &Node, to: Node, what: impl Into<String>, why: impl Into<String>) -> Self {
        let groups = vec![group([from.id], [to.id])];
        Self::new(to, groups, what, why)
    }
}

/// Every step it takes until nothing in `line` gets any shorter.
pub fn simplify(line: &Node, style: Style) -> Result<Vec<Change>, Stuck> {
    let mut all: Vec<Change> = Vec::new();
    let mut now = line.clone();
    while let Some((mut id, moves)) = next(&now, style)? {
        let last = moves.len();
        for (i, one) in moves.into_iter().enumerate() {
            // What still changes has to stay in one piece.
            let after = now.swapped(id, &one.to, one.splice && i + 1 == last);
            id = one.to.id;
            if tex(&after, style) != tex(&now, style) {
                all.push(Change {
                    after: after.clone(),
                    groups: one.groups,
                    what: one.what,
                    why: one.why,
                    hop: false,
                    long: one.long,
                });
            }
            now = after;
        }
        if all.len() > 60 || now.count() > 400 {
            return Err(tr!("solve.simplify.this_takes_more_steps_than_anybody_would").into());
        }
    }
    Ok(all)
}

/// What comes out of `simplify` in the end.
pub fn simple(node: &Node, style: Style) -> Result<Node, Stuck> {
    let last = simplify(node, style)?.pop();
    Ok(last.map_or_else(|| node.clone(), |change| change.after))
}

/// The first part something can be done with, and what.
fn next(node: &Node, style: Style) -> Result<Option<(Id, Vec<Move>)>, Stuck> {
    // Written out, there would be nothing left to see of what they share.
    if let Some(moves) = cancel(node, style)? {
        return Ok(Some((node.id, moves)));
    }
    for part in node.parts() {
        if let Some(found) = next(part, style)? {
            return Ok(Some(found));
        }
    }
    let moves = match &node.kind {
        Pow(base, times) => power(node, base, times, style)?,
        Root(inside, index) => root(node, inside, *index, style)?,
        Mul(factors) => multiply(node, factors, style)?,
        Ratio(top, low) => ratio(node, top, low)?,
        Div(top, low) => divide(node, top, low)?,
        Add(terms) => add(node, terms)?,
        Call("fact", _) | Choose(..) => count(node, style)?,
        Call(..) | Log(..) => function(node, style),
        Neg(a) if a.is_zero() => Some(vec![Move::whole(
            node,
            Node::whole(0),
            tr!("solve.simplify.drop_the_zero"),
            tr!("solve.simplify.adding_nothing_changes_nothing"),
        )]),
        // What is behind brackets with a minus before them.
        Neg(a) if matches!(a.kind, Add(_)) => {
            let to = Node::sum(a.terms().into_iter().map(Node::minus).collect());
            let pairs = a.terms().into_iter().zip(to.terms());
            let pairs = pairs.map(|(a, b)| group([a.id], [b.id]));
            Some(vec![
                Move::new(
                    to.clone(),
                    pairs.collect(),
                    tr!("solve.simplify.remove_the_brackets"),
                    tr!("solve.simplify.the_minus_in_front_takes_away_everything"),
                )
                .spliced(),
            ])
        }
        _ => None,
    };
    // A rule that changes nothing would never come to an end.
    let changes = moves.filter(|all| all.last().is_some_and(|last| last.to.key() != node.key()));
    Ok(changes.map(|moves| (node.id, moves)))
}

type Found = Result<Option<Vec<Move>>, Stuck>;

/// Whether there is still something to be done here that is not for this file.
fn pending(node: &Node) -> bool {
    matches!(node.kind, Slope(..) | Area(..) | Reach(..) | Sum(..) | Limit(..))
}

/// A logarithm, an absolute value or another function that has a plain one.
fn function(node: &Node, style: Style) -> Option<Vec<Move>> {
    if let Call("abs", inside) = &node.kind {
        let size = match inside.plain() {
            Some(q) if q.top < 0 => Node::number(q.minus(), inside.decimal()),
            Some(q) => Node::number(q, inside.decimal()),
            None if inside.value(&|_| None)? < 0.0 => {
                Node::sum(inside.terms().into_iter().map(Node::minus).collect())
            }
            None => (**inside).clone(),
        };
        return Some(vec![Move::whole(
            node,
            size,
            tr!("solve.simplify.take_the_absolute_value"),
            tr!("solve.simplify.its_distance_from_0"),
        )]);
    }
    if let Call(name, inside) = &node.kind
        && let Some(to) = exact(name, inside)
    {
        return Some(vec![Move::whole(
            node,
            to,
            tr!("solve.simplify.work_out_the_function", term = tex(node, style)),
            tr!("solve.simplify.an_angle_with_an_exact_value"),
        )]);
    }
    let (base, inside) = logged(node)?;
    let key = base.key();
    let fits = base.plain().is_none_or(|q| q.top > 0 && q != Q::ONE);
    let to = match &inside.kind {
        _ if !fits => return None,
        Pow(own, times) if own.key() == key => (**times).clone(),
        _ if inside.key() == key => Node::whole(1),
        _ if inside.plain() == Some(Q::ONE) => Node::whole(0),
        _ => Node::number(exponent(base.plain()?, inside.plain()?)?, false),
    };
    let why = tr!("solve.exponents.the_logarithm_asks", base = tex(&base, style));
    Some(vec![Move::whole(
        node,
        to,
        tr!("solve.simplify.work_out_the_logarithm"),
        why,
    )])
}

fn power(node: &Node, base: &Node, times: &Node, style: Style) -> Found {
    if let Some((own, inside)) = logged(times)
        && own.key() == base.key()
    {
        let why = tr!("solve.exponents.the_logarithm_asks", base = tex(base, style));
        return Ok(Some(vec![Move::whole(
            node,
            inside.clone(),
            tr!("solve.simplify.the_power_undoes_the_logarithm"),
            why,
        )]));
    }
    let Some(count) = times.plain().filter(|q| q.is_whole()) else {
        return Ok(None);
    };
    let (one, whole) = (Q::ONE, count.top);
    let tex = |node: &Node| tex(node, style);
    if whole == 0 {
        if base.is_zero() {
            return Err(tr!("solve.simplify.0_0_has_no_value").into());
        }
        let why = tr!("solve.simplify.every_time_the_power_drops_by_one");
        let to = Node::whole(1);
        return Ok(Some(vec![Move::whole(
            node,
            to,
            tr!("solve.simplify.a_power_of_0_makes_1"),
            why,
        )]));
    }
    if count == one {
        let why = tr!("solve.simplify.one_copy_of_a_number_is_just");
        return Ok(Some(vec![Move::whole(
            node,
            base.clone(),
            tr!("solve.simplify.drop_the_power_of_1"),
            why,
        )]));
    }
    if whole.abs() > 60 {
        return Err(crate::interface::i18n::label(LARGE).into());
    }
    if let Some(q) = base.plain() {
        if q == Q::ZERO && whole < 0 {
            return Err(crate::interface::i18n::label(ZERO_BELOW).into());
        }
        let value = q.power(whole as i64).ok_or(crate::interface::i18n::label(LARGE))?;
        let to = Node::number(value, base.decimal());
        let (what, base) = (
            tr!("solve.simplify.work_out_the_power_term", term = tex(node)),
            tex(base),
        );
        let why = if whole < 0 {
            tr!(
                "solve.simplify.the_minus_in_the_power_means_one",
                current = -whole,
                base = base
            )
        } else {
            tr!(
                "solve.simplify.a_power_is_repeated_multiplication_the_small",
                base = base,
                current = tex(&to)
            )
        };
        return Ok(Some(vec![Move::whole(node, to, what, why)]));
    }
    Ok(match &base.kind {
        Add(terms) if (2..=6).contains(&whole) => {
            if terms.len().pow(whole as u32) > 200 {
                return Err(tr!("solve.simplify.this_gets_too_long_when_it_is").into());
            }
            let copies: Vec<Node> = (0..whole)
                .map(|i| if i == 0 { base.clone() } else { anew(base) })
                .collect();
            let ids: Vec<Id> = copies.iter().map(|copy| copy.id).collect();
            let to = Node::product(copies);
            Some(vec![Move::new(
                to,
                vec![group([node.id], ids)],
                tr!("solve.simplify.write_the_power_out"),
                tr!("solve.simplify.the_small_number_counts_how_many_copies"),
            )])
        }
        Add(_) => None,
        Pow(inner, by) if by.plain().is_some() => {
            let to = Term::of(node).ok_or(crate::interface::i18n::label(LARGE))?.node();
            let (a, b) = (tex(by), tex(times));
            let why = tr!(
                "solve.simplify.there_are_b_groups_with_a_copies",
                b = b,
                a = a,
                current = tex(inner)
            );
            Some(vec![Move::whole(
                node,
                to,
                tr!("solve.simplify.multiply_the_exponents"),
                why,
            )])
        }
        Root(inside, index) if inside.plain().is_some() || count == Q::whole((*index).into()) => {
            let to = if count == Q::whole((*index).into()) {
                (**inside).clone()
            } else {
                Term::of(node).ok_or(crate::interface::i18n::label(LARGE))?.node()
            };
            Some(vec![Move::whole(
                node,
                to,
                tr!("solve.simplify.the_power_undoes_the_root"),
                tr!("solve.simplify.the_root_asks_which_number_gives_this"),
            )])
        }
        Mul(_) | Div(..) | Neg(_) => {
            let to = Term::of(node).ok_or(crate::interface::i18n::label(LARGE))?.node();
            Some(vec![Move::whole(
                node,
                to,
                tr!("solve.simplify.the_power_goes_to_every_factor"),
                tr!("solve.simplify.every_copy_of_the_bracket_brings_one"),
            )])
        }
        _ if whole < 0 => {
            let to = Term::of(node).ok_or(crate::interface::i18n::label(LARGE))?.node();
            let why = tr!("solve.simplify.the_minus_in_the_power_means_one_2");
            Some(vec![Move::whole(
                node,
                to,
                tr!("solve.simplify.write_it_as_a_fraction"),
                why,
            )])
        }
        _ => None,
    })
}

/// The same thing once more, as a thing of its own.
pub fn anew(node: &Node) -> Node {
    Node::new(node.with(&mut anew).kind)
}

fn root(node: &Node, inside: &Node, index: u32, style: Style) -> Found {
    let Some(q) = inside.plain() else {
        return Ok(None);
    };
    if q.top < 0 && index % 2 == 0 {
        return Err(tr!("solve.simplify.there_is_a_root_of_a_negative").into());
    }
    let ask = tr!("solve.equation.the_root_asks_which_number_multiplied_by");
    if let Some(value) = q.root(index) {
        let to = Node::number(value, inside.decimal());
        return Ok(Some(vec![Move::whole(
            node,
            to,
            tr!("solve.equation.take_the_root"),
            ask,
        )]));
    }
    let of = |node: Node| Node::new(Root(Box::new(node), index));
    if q.top < 0 {
        let to = of(Node::number(q.minus(), inside.decimal())).minus();
        let why = tr!("solve.simplify.an_odd_number_of_minuses_multiplied_together");
        return Ok(Some(vec![Move::whole(
            node,
            to,
            tr!("solve.simplify.take_the_minus_out_of_the_root"),
            why,
        )]));
    }
    if let Div(top, low) = &inside.kind {
        let to = Node::over(of((**top).clone()), of((**low).clone()));
        return Ok(Some(vec![Move::whole(
            node,
            to,
            tr!("solve.simplify.split_the_root_in_two"),
            tr!("solve.simplify.the_root_of_a_fraction_is_the"),
        )]));
    }
    if !q.is_whole() {
        return Ok(None);
    }
    // The largest number that leaves the root whole.
    let most = (q.top as f64).powf(1.0 / f64::from(index)) as i128 + 1;
    if most > 2_000_000 {
        return Err(crate::interface::i18n::label(LARGE).into());
    }
    let fits = |k: &i128| k.checked_pow(index).is_some_and(|power| q.top % power == 0);
    let Some(k) = (2..=most).rev().find(fits) else {
        return Ok(None);
    };
    let square = k.pow(index);
    let (clean, rest) = (Node::whole(square), Node::whole(q.top / square));
    let split = of(Node::product(vec![clean.clone(), rest.clone()]));
    let to = Node::product(vec![Node::whole(k), of(rest.clone())]);
    let whole = |n: i128| tex(&Node::whole(n), style);
    let (name, kind) = match index {
        2 => (
            tr!("solve.simplify.square_number"),
            tr!("solve.simplify.square_numbers"),
        ),
        _ => (tr!("symbols.power"), tr!("solve.simplify.whole_powers")),
    };
    Ok(Some(vec![
        Move::new(
            split,
            vec![group([inside.id], [clean.id, rest.id])],
            tr!(
                "solve.simplify.find_a_name_hiding_inside_the_root",
                name = name
            ),
            tr!(
                "solve.simplify.kind_have_a_clean_root_so_we",
                kind = kind,
                value = whole(square)
            ),
        ),
        Move::new(
            to.clone(),
            vec![group([clean.id], [to.parts()[0].id])],
            tr!(
                "solve.simplify.take_the_out_of_the_root",
                value = whole(square)
            ),
            tr!(
                "solve.simplify.its_root_is_what_has_no_clean",
                value = whole(k)
            ),
        ),
    ]))
}

fn multiply(node: &Node, factors: &[Node], style: Style) -> Found {
    if let Some(zero) = factors.iter().find(|factor| factor.is_zero()) {
        let why = tr!("solve.simplify.zero_copies_of_anything_is_zero");
        return Ok(Some(vec![Move::new(
            zero.clone(),
            Vec::new(),
            tr!("solve.simplify.zero_wipes_it_out"),
            why,
        )]));
    }
    if factors.iter().any(pending) {
        return Ok(None);
    }
    // Brackets around a product change nothing.
    if factors.iter().any(|factor| matches!(factor.kind, Mul(_))) {
        let flat = |factor: &Node| match &factor.kind {
            Mul(inner) => inner.clone(),
            _ => vec![factor.clone()],
        };
        let all: Vec<Node> = factors.iter().flat_map(flat).collect();
        let to = Node {
            id: node.id,
            kind: Mul(all),
        };
        let inner = multiply(
            &to,
            to.parts()
                .into_iter()
                .cloned()
                .collect::<Vec<_>>()
                .as_slice(),
            style,
        )?;
        return Ok(Some(inner.unwrap_or_else(|| {
            vec![Move::new(
                Node::product(to.parts().into_iter().cloned().collect()),
                Vec::new(),
                tr!("solve.simplify.remove_the_brackets"),
                tr!("solve.simplify.the_order_of_multiplying_does_not_matter"),
            )]
        })));
    }
    let sums: Vec<usize> = (0..factors.len())
        .filter(|&i| matches!(factors[i].kind, Add(_)))
        .collect();
    let bar = factors.iter().any(|factor| matches!(factor.kind, Div(..)));
    if !sums.is_empty() {
        // A fraction with letters below comes before what it multiplies.
        return expand(factors, &sums).map(Some);
    }
    let term = Term::of(node).ok_or(crate::interface::i18n::label(LARGE))?;
    let to = term.node();
    let numbers = factors
        .iter()
        .filter(|factor| factor.plain().is_some())
        .count();
    // `2/3 x` is as short as it gets.
    let fraction = factors[0]
        .plain()
        .is_some_and(|q| matches!(&factors[0].kind, Div(..)) && q.top > 1 && !q.is_whole());
    if fraction && numbers == 1 && factors.len() == 2 && matches!(factors[1].kind, Var(_)) {
        return Ok(None);
    }
    let words = if numbers == factors.len() && !bar {
        let minuses = factors.iter().filter(|f| matches!(f.kind, Neg(_))).count();
        let why = match minuses {
            0 => tr!("solve.simplify.multiplication_is_done_before_adding_and_subtracting"),
            n if n % 2 == 0 => {
                tr!("solve.simplify.two_minuses_make_a_plus_a_minus")
            }
            _ => tr!("solve.simplify.one_minus_stays_a_minus_several_debts"),
        };
        (tr!("solve.simplify.multiply_the_numbers"), why)
    } else if bar {
        (
            tr!("solve.simplify.multiply_the_fractions"),
            tr!("solve.simplify.top_times_top_bottom_times_bottom"),
        )
    } else if factors.iter().any(|f| matches!(f.kind, Root(..))) && numbers < 2 {
        let why = tr!("solve.simplify.the_product_of_two_roots_is_the");
        (tr!("solve.simplify.multiply_the_roots"), why)
    } else if numbers < 2
        && term.bases.len() < factors.len() - numbers
        && !factors.iter().any(|f| matches!(f.kind, Pow(..)))
    {
        let why = tr!("solve.factor.the_small_number_just_counts_how_many");
        (tr!("solve.factor.write_it_as_a_power"), why)
    } else if numbers < 2 && term.bases.len() < factors.len() - numbers {
        let why = tr!("solve.simplify.every_factor_brings_its_own_copies_and");
        (tr!("solve.simplify.add_the_exponents"), why)
    } else if numbers < 2 {
        (
            tr!("solve.simplify.tidy_up_the_multiplication"),
            tr!("solve.simplify.the_order_of_multiplying_does_not_matter"),
        )
    } else {
        (
            tr!("solve.simplify.multiply_the_terms"),
            tr!("solve.simplify.numbers_multiply_with_numbers_letters_with_letters"),
        )
    };
    if bar && numbers == factors.len() {
        // Before anything is divided.
        let (mut top, mut low) = (Q::ONE, Q::ONE);
        for factor in factors {
            let (a, b) = match &factor.kind {
                Div(a, b) => (a.plain(), b.plain()),
                Neg(inner) => match &inner.kind {
                    Div(a, b) => (a.plain().map(Q::minus), b.plain()),
                    _ => (factor.plain(), Some(Q::ONE)),
                },
                _ => (factor.plain(), Some(Q::ONE)),
            };
            top = top
                .times(a.ok_or(crate::interface::i18n::label(LARGE))?)
                .ok_or(crate::interface::i18n::label(LARGE))?;
            low = low
                .times(b.ok_or(crate::interface::i18n::label(LARGE))?)
                .ok_or(crate::interface::i18n::label(LARGE))?;
        }
        let decimal = node.decimal();
        let size = Q::new(top.top.abs(), top.low).ok_or(crate::interface::i18n::label(LARGE))?;
        let over = Node::over(Node::number(size, decimal), Node::number(low, decimal));
        let to = if top.top < 0 { over.minus() } else { over };
        return Ok(Some(vec![Move::whole(node, to, words.0, words.1)]));
    }
    Ok(Some(vec![Move::whole(node, to, words.0, words.1)]))
}

/// Multiplies a sum by all that stands next to it, or by another sum.
fn expand(factors: &[Node], sums: &[usize]) -> Result<Vec<Move>, Stuck> {
    let first = &factors[sums[0]];
    let others: Vec<&Node> = (0..factors.len())
        .filter(|i| !sums.contains(i))
        .map(|i| &factors[i])
        .collect();
    let mut terms = Vec::new();
    let mut groups = Vec::new();
    let (what, why, rest): (_, _, Vec<Node>);
    if others.is_empty() {
        let second = &factors[sums[1]];
        for a in first.terms() {
            for b in second.terms() {
                let product = Term::of(&a).and_then(|a| a.times(&Term::of(&b)?));
                let product = product.ok_or(crate::interface::i18n::label(LARGE))?.node();
                groups.push(group([a.id, b.id], both(&product)));
                terms.push(product);
            }
        }
        what = tr!("solve.simplify.multiply_every_term_with_every_term");
        why = tr!("solve.simplify.everything_in_the_first_bracket_meets_everything");
        rest = sums[2..].iter().map(|&i| factors[i].clone()).collect();
    } else {
        let by: Vec<Node> = others.into_iter().cloned().collect();
        let ids: Vec<Id> = by.iter().map(|one| one.id).collect();
        let by = Term::of(&Node::product(by)).ok_or(crate::interface::i18n::label(LARGE))?;
        for (i, a) in first.terms().iter().enumerate() {
            let product = Term::of(a)
                .and_then(|a| by.times(&a))
                .ok_or(crate::interface::i18n::label(LARGE))?
                .node();
            let mut from = vec![a.id];
            if i == 0 {
                from.extend(&ids);
            }
            groups.push(group(from, both(&product)));
            terms.push(product);
        }
        what = tr!("solve.simplify.multiply_everything_inside_the_brackets");
        why = tr!("solve.simplify.the_factor_next_to_it_applies_to");
        rest = sums[1..].iter().map(|&i| factors[i].clone()).collect();
    }
    if terms.len() > MOST {
        return Err(tr!("solve.simplify.this_gets_too_long_when_it_is").into());
    }
    let mut all = vec![Node::sum(terms)];
    all.extend(rest);
    Ok(vec![
        Move::new(Node::product(all), groups, what, why).spliced(),
    ])
}

/// A thing, and what is behind its minus: a minus before the brackets may take that one away.
fn both(node: &Node) -> Vec<Id> {
    match &node.kind {
        Neg(inner) => vec![node.id, inner.id],
        _ => vec![node.id],
    }
}

fn ratio(node: &Node, top: &Node, low: &Node) -> Found {
    if low.is_zero() {
        return Err(crate::interface::i18n::label(ZERO_BELOW).into());
    }
    let (a, b) = (top.plain(), low.plain());
    if let (Some(a), Some(b)) = (a, b) {
        let value = a.over(b).ok_or(crate::interface::i18n::label(LARGE))?;
        let fraction = matches!(top.kind, Div(..)) || matches!(low.kind, Div(..));
        if !fraction && (value.is_whole() || node.decimal() && value.ends()) {
            let why = tr!("solve.simplify.how_many_times_does_the_second_number");
            let to = Node::number(value, true);
            return Ok(Some(vec![Move::whole(
                node,
                to,
                tr!("solve.simplify.divide_the_numbers"),
                why,
            )]));
        }
    }
    let to = Node::over(top.clone(), low.clone());
    let why = tr!("solve.simplify.a_fraction_is_a_division_that_is");
    Ok(Some(vec![Move::new(
        to,
        Vec::new(),
        tr!("solve.simplify.write_it_as_a_fraction"),
        why,
    )]))
}

fn divide(node: &Node, top: &Node, low: &Node) -> Found {
    if low.is_zero() {
        return Err(crate::interface::i18n::label(ZERO_BELOW).into());
    }
    if top.is_zero() {
        let why = tr!("solve.simplify.zero_shared_by_any_number_is_still");
        let to = Node::whole(0);
        return Ok(Some(vec![Move::whole(
            node,
            to,
            tr!("solve.simplify.zero_stays_zero"),
            why,
        )]));
    }
    if top.any(&|part| pending(part) || matches!(part.kind, PlusMinus(..))) {
        return Ok(None);
    }
    let bar = |node: &Node| match &node.kind {
        Div(..) => true,
        Neg(a) => matches!(a.kind, Div(..)),
        _ => false,
    };
    // A fraction in a fraction: dividing by it is multiplying by it upside down.
    if bar(low) || bar(top) {
        let (inner, minus) = match &low.kind {
            Neg(a) => (&**a, true),
            _ => (low, false),
        };
        let flipped = match &inner.kind {
            Div(a, b) if a.plain() == Some(Q::ONE) => (**b).clone(),
            Div(a, b) => Node::over((**b).clone(), (**a).clone()),
            _ => Node::over(Node::whole(1), inner.clone()),
        };
        let flipped = if minus { flipped.minus() } else { flipped };
        let to = Node::product(vec![top.clone(), flipped.clone()]);
        return Ok(Some(vec![Move::new(
            to,
            vec![group([low.id], [flipped.id])],
            tr!("solve.simplify.flip_the_second_fraction_and_multiply"),
            tr!("solve.simplify.dividing_by_a_half_means_asking_how"),
        )]));
    }
    if let (Some(a), Some(b)) = (top.plain(), low.plain()) {
        let value = a.over(b).ok_or(crate::interface::i18n::label(LARGE))?;
        let to = Node::number(value, node.decimal());
        let words = if value.is_whole() || node.decimal() && value.ends() {
            (
                tr!("solve.simplify.divide_the_numbers"),
                tr!("solve.simplify.how_many_times_does_the_bottom_number"),
            )
        } else if a.top < 0 && b.top < 0 && a.top.abs() == value.top {
            (
                tr!("solve.simplify.two_minuses_make_a_plus"),
                tr!("solve.simplify.a_minus_means_turn_around_and_who"),
            )
        } else if a.top.abs() == value.top.abs() {
            (
                tr!("solve.simplify.put_the_minus_in_front"),
                tr!("solve.simplify.one_minus_in_a_fraction_makes_all"),
            )
        } else {
            (
                tr!("solve.simplify.simplify_the_fraction"),
                tr!("solve.simplify.top_and_bottom_share_a_factor_dividing"),
            )
        };
        return Ok(Some(vec![Move::whole(node, to, words.0, words.1)]));
    }
    if top.key() == low.key() {
        let why = tr!("solve.simplify.anything_divided_by_itself_is_1");
        let to = Node::whole(1);
        return Ok(Some(vec![Move::new(
            to,
            Vec::new(),
            tr!("solve.simplify.cancel_top_and_bottom"),
            why,
        )]));
    }
    // No root stays below the bar.
    let own = Term::of(low).ok_or(crate::interface::i18n::label(LARGE))?;
    let below = own.bases.iter().find_map(|(base, times)| match &base.kind {
        Root(inside, 2) if *times == 1 => inside.plain().map(|_| base.clone()),
        _ => None,
    });
    if let Some(root) = below.filter(|_| !matches!(low.kind, Add(_))) {
        let [a, b] = [anew(&root), anew(&root)];
        let to = Node::over(
            Node::product(vec![top.clone(), a]),
            Node::product(vec![low.clone(), b]),
        );
        return Ok(Some(vec![Move::new(
            to,
            Vec::new(),
            tr!("solve.simplify.get_the_root_out_of_the_bottom"),
            tr!("solve.simplify.multiplying_top_and_bottom_by_the_same"),
        )]));
    }
    if let Add(terms) = &top.kind {
        return Ok(share(node, terms, low));
    }
    if matches!(low.kind, Add(_)) {
        return Ok(None);
    }
    let to = Term::of(node).ok_or(crate::interface::i18n::label(LARGE))?.node();
    let share = tr!("solve.simplify.top_and_bottom_share_a_factor_dividing");
    Ok(Some(vec![Move::whole(
        node,
        to,
        tr!("solve.simplify.simplify_the_fraction"),
        share,
    )]))
}

/// A sum over something.
fn share(node: &Node, terms: &[Node], low: &Node) -> Option<Vec<Move>> {
    if let Some(by) = low.plain() {
        let all: Option<Vec<Term>> = terms.iter().map(Term::of).collect();
        let all = all?;
        let each: Option<Vec<Q>> = all.iter().map(|term| term.count.over(by)).collect();
        let each = each?;
        let decimal = node.decimal();
        if each.iter().all(|q| q.is_whole() || decimal && q.ends()) {
            let next: Vec<Node> = (all.iter().zip(&each))
                .map(|(term, q)| term.with(*q).node())
                .collect();
            let pairs = terms.iter().zip(&next).map(|(a, b)| group([a.id], both(b)));
            let groups = pairs.collect();
            return Some(vec![
                Move::new(
                    Node::sum(next),
                    groups,
                    tr!("solve.simplify.divide_each_term"),
                    tr!("solve.simplify.sharing_a_sum_is_the_same_as"),
                )
                .spliced(),
            ]);
        }
        // A factor all of them have in common.
        let whole = all.iter().all(|term| term.count.is_whole()) && by.is_whole();
        let common = all
            .iter()
            .fold(by.top, |all, term| super::node::gcd(all, term.count.top));
        let common = common * if by.top < 0 { -1 } else { 1 };
        if whole && common != 1 {
            let cut = |q: Q| q.over(Q::whole(common));
            let next: Option<Vec<Node>> = all
                .iter()
                .map(|term| Some(term.with(cut(term.count)?).node()))
                .collect();
            let to = Node::over(Node::sum(next?), Node::whole(by.top / common));
            return Some(vec![Move::whole(
                node,
                to,
                tr!("solve.simplify.simplify_the_fraction"),
                tr!("solve.simplify.everything_in_it_shares_a_factor_dividing"),
            )]);
        }
        return None;
    }
    // One sum may go into the other.
    let names = node.letters();
    let [name] = &names[..] else { return None };
    let top = Node::sum(terms.to_vec());
    let rest = goes(&powers(&top, name)?, &powers(low, name)?)?;
    let rest = sum(&rest, name, node.decimal());
    let factor = low.clone();
    let split = Node::over(Node::product(vec![factor.clone(), rest.clone()]), anew(low));
    Some(vec![
        Move::new(
            split,
            vec![group(
                terms.iter().map(|term| term.id),
                [factor.id, rest.id],
            )],
            tr!("solve.simplify.write_the_top_as_a_product"),
            tr!("solve.simplify.the_bottom_hides_in_the_top_as"),
        ),
        Move::new(
            rest,
            Vec::new(),
            tr!("solve.simplify.cancel_what_top_and_bottom_share"),
            tr!("solve.simplify.anything_divided_by_itself_is_1"),
        ),
    ])
}

/// One sum of powers divided by another, if nothing is left over.
fn goes(top: &[Q], low: &[Q]) -> Option<Vec<Q>> {
    let mut rest = top.to_vec();
    let steps = (top.len() + 1).checked_sub(low.len())?;
    let mut all = vec![Q::ZERO; steps];
    for i in (0..steps).rev() {
        let by = rest[i + low.len() - 1].over(*low.last()?)?;
        all[i] = by;
        for (j, q) in low.iter().enumerate() {
            rest[i + j] = rest[i + j].plus(q.times(by)?.minus())?;
        }
    }
    let clean = rest.iter().all(|q| *q == Q::ZERO);
    (clean && steps > 0 && low.len() > 1).then_some(all)
}

fn add(node: &Node, terms: &[Node]) -> Found {
    let inner = |term: &Node| match &term.kind {
        Add(_) => Some(term.clone()),
        Neg(a) if matches!(a.kind, Add(_)) => Some((**a).clone()),
        _ => None,
    };
    if terms.iter().any(|term| inner(term).is_some()) {
        let minus = |term: &Node| matches!(term.kind, Neg(_)) && inner(term).is_some();
        let turned = terms.iter().any(minus);
        let mut all = Vec::new();
        let mut groups = Vec::new();
        for term in terms {
            match inner(term) {
                Some(sum) if minus(term) => {
                    for one in sum.terms() {
                        let next = one.clone().minus();
                        groups.push(group([one.id], [next.id]));
                        all.push(next);
                    }
                }
                Some(sum) => all.extend(sum.terms()),
                None => all.push(term.clone()),
            }
        }
        let why = if turned {
            tr!("solve.simplify.a_minus_in_front_of_brackets_takes")
        } else {
            tr!("solve.simplify.we_are_only_adding_here_so_the")
        };
        let to = Node::sum(all);
        return Ok(Some(vec![Move::new(
            to,
            groups,
            tr!("solve.simplify.remove_the_brackets"),
            why,
        )]));
    }
    if terms.iter().any(Node::is_zero) {
        let left = terms.iter().filter(|term| !term.is_zero()).cloned();
        let to = Node::sum(left.collect());
        let why = tr!("solve.simplify.adding_nothing_changes_nothing");
        return Ok(Some(vec![Move::new(
            to,
            Vec::new(),
            tr!("solve.simplify.drop_the_zero"),
            why,
        )]));
    }
    // Slopes are worked out before anything is added.
    if terms.iter().any(|term| term.any(&pending)) || terms.iter().any(|t| matches!(t.kind, PlusMinus(..))) {
        return Ok(None);
    }
    // A sum over a number can only be added to others in pieces.
    let shared = terms.iter().find_map(|term| {
        let (inside, minus) = match &term.kind {
            Neg(a) => (&**a, true),
            _ => (term, false),
        };
        match &inside.kind {
            Div(top, low) if matches!(top.kind, Add(_)) && low.plain().is_some() => {
                Some((term, (**top).clone(), (**low).clone(), minus))
            }
            _ => None,
        }
    });
    if let Some((term, top, low, minus)) = shared {
        let mut groups = Vec::new();
        let mut split = Vec::new();
        for one in top.terms() {
            let whole = match one.kind.clone() {
                Neg(a) => Node::over(*a, anew(&low)).minus(),
                _ => Node::over(one.clone(), anew(&low)),
            };
            let whole = if minus { whole.minus() } else { whole };
            groups.push(group([one.id], [whole.id]));
            split.push(whole);
        }
        let own = |one: &Node| {
            if one.id == term.id {
                split.clone()
            } else {
                vec![one.clone()]
            }
        };
        let to = Node::sum(terms.iter().flat_map(own).collect());
        let why = tr!("solve.simplify.sharing_a_sum_is_the_same_as");
        return Ok(Some(vec![Move::new(
            to,
            groups,
            tr!("solve.simplify.split_the_fraction"),
            why,
        )]));
    }
    let all: Option<Vec<Term>> = terms.iter().map(Term::of).collect();
    let all = all.ok_or(crate::interface::i18n::label(LARGE))?;
    // The terms that count the same, by where they stand.
    let mut kinds: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, term) in all.iter().enumerate() {
        let unit = term.unit();
        match kinds.iter_mut().find(|(own, _)| *own == unit) {
            Some((_, own)) => own.push(i),
            None => kinds.push((unit, vec![i])),
        }
    }
    let decimal = node.decimal();
    let total = |own: &[usize]| -> Result<Q, Stuck> {
        let mut own = own.iter().map(|&i| all[i].count);
        let sum = own.try_fold(Q::ZERO, Q::plus);
        sum.ok_or_else(|| crate::interface::i18n::label(LARGE).into())
    };
    let broken = |own: &[usize]| {
        let mut own = own.iter().map(|&i| all[i].count);
        own.any(|q| !(q.is_whole() || decimal && q.ends()))
    };
    if let Some((_, own)) = kinds.iter().find(|(_, own)| own.len() > 1 && broken(own)) {
        let gone = total(own)? == Q::ZERO;
        if !gone {
            return fractions(terms, &all, own).map(Some);
        }
    }
    if kinds.iter().all(|(_, own)| own.len() == 1) {
        return Ok(None);
    }
    let mut next = Vec::new();
    let mut groups = Vec::new();
    for (_, own) in &kinds {
        if own.len() == 1 {
            next.push(terms[own[0]].clone());
            continue;
        }
        let ids = own.iter().map(|&i| terms[i].id);
        let count = total(own)?;
        if count == Q::ZERO {
            groups.push(group(ids, []));
            continue;
        }
        let one = Term {
            decimal,
            ..all[own[0]].with(count)
        };
        let one = one.node();
        groups.push(group(ids, [one.id]));
        next.push(one);
    }
    let numbers = all.iter().all(|term| term.bases.is_empty());
    let gone = groups.iter().all(|group| group.after.is_empty());
    let (what, why) = if gone {
        (
            tr!("solve.simplify.they_cancel"),
            tr!("solve.simplify.one_takes_away_exactly_what_the_other"),
        )
    } else if numbers {
        (
            tr!("solve.simplify.add_or_subtract_the_numbers"),
            tr!("solve.simplify.plain_numbers_can_be_squashed_into_one"),
        )
    } else {
        (
            tr!("solve.simplify.combine_the_matching_terms"),
            tr!("solve.simplify.they_count_the_same_thing_like_3"),
        )
    };
    Ok(Some(vec![Move::new(Node::sum(next), groups, what, why)]))
}

/// Adds terms that are fractions of the same thing.
fn fractions(terms: &[Node], all: &[Term], own: &[usize]) -> Result<Vec<Move>, Stuck> {
    let low = own.iter().map(|&i| all[i].count.low);
    let low = low.fold(1, lcm);
    if low > 1_000_000_000 {
        return Err(crate::interface::i18n::label(LARGE).into());
    }
    let mut same = terms.to_vec();
    let mut tops = Vec::new();
    let mut groups = Vec::new();
    let mut bars = Vec::new();
    for &i in own {
        let top = all[i]
            .count
            .times(Q::whole(low))
            .ok_or(crate::interface::i18n::label(LARGE))?;
        let size = Q::whole(top.top.abs());
        let above = Term {
            decimal: false,
            ..all[i].with(size)
        };
        let above = above.node();
        let below = Node::whole(low);
        let bar = Node::over(above.clone(), below.clone());
        let top = if top.top < 0 {
            tops.push(anew(&above).minus());
            bar.minus()
        } else {
            tops.push(above.clone());
            bar
        };
        groups.push(group([terms[i].id], [top.id]));
        bars.push((above.id, below.id));
        same[i] = top;
    }
    let below = Node::whole(low);
    let joined: Vec<Group> = (bars.iter().zip(&tops))
        .map(|((above, _), top)| group([*above], [top.id]))
        .chain([group(bars.iter().map(|(_, below)| *below), [below.id])])
        .collect();
    let one = Node::over(Node::sum(tops), below);
    let mut left = Vec::new();
    for (i, term) in same.iter().enumerate() {
        if i == own[0] {
            left.push(one.clone());
        } else if !own.contains(&i) {
            left.push(term.clone());
        }
    }
    let mut moves = vec![
        Move::new(
            Node::sum(same),
            groups,
            tr!("solve.simplify.give_the_fractions_the_same_bottom_number"),
            tr!("solve.simplify.you_can_only_add_slices_of_the"),
        ),
        Move::new(
            Node::sum(left),
            joined,
            tr!("solve.simplify.write_it_as_one_fraction"),
            tr!("solve.simplify.the_slices_are_the_same_size_now"),
        ),
    ];
    for one in &mut moves {
        one.long = true;
    }
    Ok(moves)
}
