//! Writing a sum as a product.

use super::node::{Kind::*, Node, Q, gcd};
use super::simplify::Stuck;
use super::term::{Term, powers, sum};
use super::{End, Story, group};

const NONE: &str = "I can't write this as a product of simpler things.";
const PULL: &str = "Every piece contains it, so we write it once in front. It is multiplying \
    into brackets, backwards.";

pub fn factor(story: &mut Story) -> Result<End, Stuck> {
    if !matches!(story.now.kind, Add(_)) {
        return Err(crate::interface::i18n::label(NONE).into());
    }
    // Matching terms belong together first.
    story.simplify()?;
    let Add(terms) = &story.now.kind else {
        return Err(crate::interface::i18n::label(NONE).into());
    };
    let before = story.all.len();
    let mut inside = story.now.clone();
    // What stands before the brackets that are still to be worked on.
    let mut front: Vec<Node> = Vec::new();
    let all: Option<Vec<Term>> = terms.iter().map(Term::of).collect();
    let all = all.ok_or(crate::interface::i18n::label(NONE))?;
    if let Some(shared) = shared(&all) {
        let rest: Option<Vec<Node>> = all.iter().map(|term| less(term, &shared)).collect();
        let rest = rest.ok_or(crate::interface::i18n::label(NONE))?;
        let factor = shared.node();
        let groups = (terms.iter().zip(&rest))
            .map(|(a, b)| group([a.id], [b.id, factor.id]))
            .collect();
        inside = Node::sum(rest);
        let to = Node::product(vec![factor.clone(), inside.clone()]);
        front.push(factor.clone());
        let what = tr!(
            "solve.factor.pull_out_what_they_share_term",
            term = story.tex(&factor)
        );
        story.add(to, groups, what, crate::interface::i18n::label(PULL));
    }
    let names = inside.letters();
    if let [name] = &names[..]
        && let Some(powers) = powers(&inside, name)
        && let [c, b, a] = powers[..]
        && [a, b, c].iter().all(|q| q.is_whole())
    {
        square(story, &front, name, [a.top, b.top, c.top])?;
    }
    if story.all.len() == before {
        return Err(crate::interface::i18n::label(NONE).into());
    }
    Ok(End::Done(None))
}

/// The most that all of these terms have in common.
fn shared(all: &[Term]) -> Option<Term> {
    if !all.iter().all(|term| term.count.is_whole()) {
        return None;
    }
    let count = all.iter().fold(0, |sum, term| gcd(sum, term.count.top));
    let mut shared = all[0].with(Q::whole(count));
    for (base, times) in &mut shared.bases {
        let key = base.key();
        for term in all {
            let own = term.bases.iter().find(|(base, _)| base.key() == key);
            *times = (*times).min(own.map_or(0, |(_, times)| *times));
        }
    }
    shared.bases.retain(|(_, times)| *times > 0);
    (count > 1 || !shared.bases.is_empty()).then_some(shared)
}

fn less(term: &Term, shared: &Term) -> Option<Node> {
    let mut term = term.with(term.count.over(shared.count)?);
    for (base, times) in &mut term.bases {
        let key = base.key();
        let own = shared.bases.iter().find(|(base, _)| base.key() == key);
        *times -= own.map_or(0, |(_, times)| *times);
    }
    term.bases.retain(|(_, times)| *times != 0);
    Some(term.node())
}

/// `ax² + bx + c` as two brackets, if there are whole numbers for it.
fn square(
    story: &mut Story,
    front: &[Node],
    name: &str,
    [a, b, c]: [i128; 3],
) -> Result<(), Stuck> {
    let line = |factors: Vec<Node>| Node::product(front.iter().cloned().chain(factors).collect());
    let piece = |x: i128, n: i128| sum(&[Q::whole(n), Q::whole(x)], name, false);
    let product = a * c;
    if c == 0 || a <= 0 || product.abs() > 1_000_000_000_000 {
        return Ok(());
    }
    // Two numbers that add up to the middle and multiply to the first times the last.
    let root = Q::whole(b * b - 4 * product).root(2);
    let Some(root) = root.filter(|q| q.is_whole()).map(|q| q.top) else {
        return Ok(());
    };
    let mut pair = [(b - root) / 2, (b + root) / 2];
    pair.sort_by_key(|n| n.abs());
    let [m, n] = pair;
    if m * n != product || m + n != b {
        return Ok(());
    }
    if b == 0 {
        // A minus stands between two squares.
        let (Some(p), Some(q)) = (Q::whole(a).root(2), Q::whole(-c).root(2)) else {
            return Ok(());
        };
        let to = line(vec![piece(p.top, q.top), piece(p.top, -q.top)]);
        let (x, y) = (story.tex(&piece(p.top, 0)), story.tex(&Node::whole(q.top)));
        story.add(
            to,
            Vec::new(),
            tr!("solve.factor.use_the_difference_of_two_squares"),
            tr!("solve.factor.it_is_x_squared_minus_y_squared", x = x, y = y),
        );
        return Ok(());
    }
    let term = |count: i128, times: usize| {
        let mut all = vec![Q::ZERO; times + 1];
        all[times] = Q::whole(count);
        sum(&all, name, false)
    };
    let split = Node::sum(vec![term(a, 2), term(m, 1), term(n, 1), term(c, 0)]);
    let bare = front.is_empty();
    let whole = |inside: Node| if bare { inside } else { line(vec![inside]) };
    let text = |n: i128| story.tex(&Node::whole(n));
    let why = tr!(
        "solve.factor.we_need_two_numbers_that_add_up",
        term = text(b),
        other = text(product),
        first = text(m),
        second = text(n)
    );
    story.add(
        whole(split),
        Vec::new(),
        tr!("solve.factor.split_the_middle_term"),
        why,
    );
    let by = gcd(a, m);
    let (p, q) = (a / by, m / by);
    let rest = n / p;
    let halves = Node::sum(vec![
        Node::product(vec![term(by, 1), piece(p, q)]),
        match rest {
            1 => piece(p, q),
            -1 => piece(p, q).minus(),
            _ if rest < 0 => Node::product(vec![Node::whole(-rest), piece(p, q)]).minus(),
            _ => Node::product(vec![Node::whole(rest), piece(p, q)]),
        },
    ]);
    let what = tr!("solve.factor.pull_out_what_each_pair_shares");
    let shared = story.tex(&piece(p, q));
    let why = tr!(
        "solve.factor.the_first_two_terms_and_the_last",
        shared = shared
    );
    story.add(whole(halves), Vec::new(), what, why);
    let (first, second) = (piece(p, q), piece(by, rest));
    let same = first.key() == second.key();
    story.add(
        line(vec![first.clone(), second]),
        Vec::new(),
        tr!("solve.factor.pull_out_the_bracket_they_share"),
        crate::interface::i18n::label(PULL),
    );
    if same {
        story.add(
            line(vec![Node::power(first, Node::whole(2))]),
            Vec::new(),
            tr!("solve.factor.write_it_as_a_power"),
            tr!("solve.factor.the_small_number_just_counts_how_many"),
        );
    }
    Ok(())
}
