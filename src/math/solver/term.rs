//! A term as a number times powers of other things, which is the form that says what can be
//! added, multiplied and cancelled.

use super::node::{Kind::*, Node, Q};

#[derive(Clone, Debug)]
pub struct Term {
    pub count: Q,
    /// Whether its number is written with decimals.
    pub decimal: bool,
    /// What is multiplied, and how often. Below zero it is divided by.
    pub bases: Vec<(Node, i64)>,
}

impl Term {
    fn number(count: Q, decimal: bool) -> Self {
        Self {
            count,
            decimal,
            bases: Vec::new(),
        }
    }

    fn base(node: &Node, times: i64) -> Self {
        Self {
            bases: vec![(node.clone(), times)],
            ..Self::number(Q::ONE, false)
        }
    }

    /// Nothing for numbers that get too large, and for a division by zero.
    pub fn of(node: &Node) -> Option<Self> {
        Some(match &node.kind {
            Num(q) => Self::number(*q, !q.is_whole()),
            Neg(a) => {
                let mut term = Self::of(a)?;
                term.count = term.count.minus();
                term
            }
            Mul(all) => {
                let one = Self::number(Q::ONE, false);
                all.iter()
                    .try_fold(one, |sum, factor| sum.times(&Self::of(factor)?))?
            }
            Div(a, b) | Ratio(a, b) => Self::of(a)?.times(&Self::of(b)?.power(-1)?)?,
            Pow(a, b) => match b.plain().filter(|q| q.is_whole() && q.top.abs() <= 60) {
                Some(times) if !matches!(a.kind, Add(_)) => Self::of(a)?.power(times.top as i64)?,
                Some(times) => Self::base(a, times.top as i64),
                None => Self::base(node, 1),
            },
            _ => Self::base(node, 1),
        })
    }

    pub fn times(&self, other: &Self) -> Option<Self> {
        let mut all = self.clone();
        all.count = all.count.times(other.count)?;
        all.decimal |= other.decimal;
        for (base, times) in &other.bases {
            let key = base.key();
            match all.bases.iter_mut().find(|(own, _)| own.key() == key) {
                Some((_, own)) => *own += times,
                None => all.bases.push((base.clone(), *times)),
            }
        }
        all.tidy()
    }

    pub fn power(&self, times: i64) -> Option<Self> {
        let mut all = self.clone();
        all.count = all.count.power(times)?;
        for (_, own) in &mut all.bases {
            *own *= times;
        }
        all.tidy()
    }

    /// Takes whole roots out of the powers of roots, and puts the rest in order.
    fn tidy(mut self) -> Option<Self> {
        for (base, times) in &mut self.bases {
            if let Root(inside, index) = &base.kind
                && let Some(q) = inside.plain().filter(|q| q.top >= 0)
            {
                let index = i64::from(*index);
                self.count = self.count.times(q.power(times.div_euclid(index))?)?;
                *times = times.rem_euclid(index);
            }
        }
        self.bases.retain(|(_, times)| *times != 0);
        self.join()?;
        // Numbers of their own before letters, and those by the alphabet.
        let order = |node: &Node| match &node.kind {
            Fixed(..) => (0, node.key()),
            Root(..) if node.letters().is_empty() => (1, node.key()),
            Var(_) => (2, node.key()),
            _ => (3, node.key()),
        };
        self.bases.sort_by_cached_key(|(base, _)| order(base));
        Some(self)
    }

    /// Puts numbers that are under roots of the same kind under one.
    fn join(&mut self) -> Option<()> {
        for index in 2..=9 {
            let own = |(base, _): &(Node, i64)| match &base.kind {
                Root(inside, own) if *own == index => inside.plain(),
                _ => None,
            };
            let all: Vec<(Q, i64)> = (self.bases.iter())
                .filter_map(|one| Some((own(one)?, one.1)))
                .collect();
            if all.iter().map(|(_, times)| times).sum::<i64>() < 2 {
                continue;
            }
            let mut inside = Q::ONE;
            for (q, times) in all {
                inside = inside.times(q.power(times)?)?;
            }
            self.bases.retain(|one| own(one).is_none());
            let inside = Node::number(inside, false);
            self.bases.push((Node::new(Root(Box::new(inside), index)), 1));
        }
        Some(())
    }

    /// What it is counted in. Terms with the same can be added.
    pub fn unit(&self) -> String {
        let all = self.bases.iter();
        all.map(|(base, times)| format!("{}^{times}*", base.key()))
            .collect()
    }

    pub fn with(&self, count: Q) -> Self {
        Self {
            count,
            ..self.clone()
        }
    }

    /// Its power of a letter, if that is all the letter does in it.
    pub fn degree(&self, name: &str) -> Option<i64> {
        let mut degree = 0;
        for (base, times) in &self.bases {
            match &base.kind {
                Var(own) if own == name => degree = *times,
                _ if base.has(name) => return None,
                _ => {}
            }
        }
        Some(degree)
    }

    fn side(&self, count: Q, above: bool) -> Node {
        let mut factors = Vec::new();
        if count != Q::ONE {
            factors.push(Node::number(count, true));
        }
        for (base, times) in &self.bases {
            if (*times > 0) == above {
                factors.push(match times.abs() {
                    1 => base.clone(),
                    times => Node::power(base.clone(), Node::whole(times.into())),
                });
            }
        }
        Node::product(factors)
    }

    pub fn node(&self) -> Node {
        if self.count == Q::ZERO {
            return Node::whole(0);
        }
        let size = Q {
            top: self.count.top.abs(),
            low: self.count.low,
        };
        let whole = self.decimal && size.ends();
        let (top, low) = if whole {
            (size, Q::ONE)
        } else {
            (Q::whole(size.top), Q::whole(size.low))
        };
        let above = self.side(top, true);
        let bar = low != Q::ONE || self.bases.iter().any(|(_, times)| *times < 0);
        let node = if bar {
            Node::over(above, self.side(low, false))
        } else {
            above
        };
        if self.count.top < 0 {
            node.minus()
        } else {
            node
        }
    }
}

/// What a letter is multiplied with in a sum that has it once, and the other terms. These may have
/// other letters in them.
pub fn line(node: &Node, name: &str) -> Option<(Term, Vec<Node>)> {
    if let Div(top, low) = &node.kind
        && matches!(top.kind, Add(_))
        && !low.has(name)
    {
        let (own, rest) = line(top, name)?;
        let by = Term::of(low)?.power(-1)?;
        let rest = rest.into_iter().map(|one| Node::over(one, (**low).clone()));
        return Some((own.times(&by)?, rest.collect()));
    }
    let mut own = None;
    let mut rest = Vec::new();
    for node in node.terms() {
        if !node.has(name) {
            rest.push(node);
            continue;
        }
        let mut term = Term::of(&node)?;
        if own.is_some() || term.degree(name)? != 1 {
            return None;
        }
        term.bases.retain(|(base, _)| !base.has(name));
        own = Some(term);
    }
    Some((own?, rest))
}

/// A sum of powers of one letter, the number alone first. Nothing if there is anything else in it.
pub fn powers(node: &Node, name: &str) -> Option<Vec<Q>> {
    /// Beyond this nobody can do anything with it.
    const MOST: usize = 12;
    let times = |a: &[Q], b: &[Q]| -> Option<Vec<Q>> {
        if a.len() + b.len() > MOST + 2 {
            return None;
        }
        let mut all = vec![Q::ZERO; a.len() + b.len() - 1];
        for (i, x) in a.iter().enumerate() {
            for (j, y) in b.iter().enumerate() {
                all[i + j] = all[i + j].plus(x.times(*y)?)?;
            }
        }
        Some(all)
    };
    let mut all = match &node.kind {
        Num(q) => vec![*q],
        Var(own) if own == name => vec![Q::ZERO, Q::ONE],
        Neg(a) => powers(a, name)?.into_iter().map(Q::minus).collect(),
        Add(terms) => {
            let mut sum = vec![Q::ZERO];
            for term in terms {
                let term = powers(term, name)?;
                sum.resize(sum.len().max(term.len()), Q::ZERO);
                for (own, more) in sum.iter_mut().zip(term) {
                    *own = own.plus(more)?;
                }
            }
            sum
        }
        Mul(factors) => {
            let mut all = vec![Q::ONE];
            for factor in factors {
                all = times(&all, &powers(factor, name)?)?;
            }
            all
        }
        Div(a, b) | Ratio(a, b) => {
            let low = powers(b, name)?;
            let [low] = low[..] else { return None };
            let top = powers(a, name)?.into_iter();
            top.map(|q| q.over(low)).collect::<Option<_>>()?
        }
        Pow(a, b) => {
            let count = b.plain().filter(|q| q.is_whole() && (0..=12).contains(&q.top))?;
            let base = powers(a, name)?;
            let mut all = vec![Q::ONE];
            for _ in 0..count.top {
                all = times(&all, &base)?;
            }
            all
        }
        _ => return None,
    };
    while all.len() > 1 && all.last() == Some(&Q::ZERO) {
        all.pop();
    }
    Some(all)
}

/// The sum these powers of a letter make, the highest first.
pub fn sum(powers: &[Q], name: &str, decimal: bool) -> Node {
    let mut terms = Vec::new();
    for (times, count) in powers.iter().enumerate().rev() {
        if *count != Q::ZERO {
            let mut term = Term::number(*count, decimal);
            if times > 0 {
                term.bases.push((Node::var(name), times as i64));
            }
            terms.push(term.node());
        }
    }
    Node::sum(terms)
}
