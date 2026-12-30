//! What a formula means: numbers, letters, and what is done with them. Numbers are exact.

use super::{counting, series};
use std::sync::atomic::{AtomicU32, Ordering};

/// The largest number that is still worked with. Up to here even ordinary numbers are exact.
const MOST: i128 = 1_000_000_000_000_000;

/// An exact number: a fraction with nothing left to divide by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Q {
    pub top: i128,
    /// Always above zero.
    pub low: i128,
}

pub fn gcd(a: i128, b: i128) -> i128 {
    if b == 0 { a.abs() } else { gcd(b, a % b) }
}

pub fn lcm(a: i128, b: i128) -> i128 {
    // Too large to be used is all that matters beyond some point.
    (a / gcd(a, b).max(1)).saturating_mul(b).saturating_abs()
}

impl Q {
    pub const ZERO: Self = Self { top: 0, low: 1 };
    pub const ONE: Self = Self { top: 1, low: 1 };

    /// Nothing for a division by zero, and for numbers that get too large.
    pub fn new(top: i128, low: i128) -> Option<Self> {
        let by = gcd(top, low) * low.signum();
        if low == 0 {
            return None;
        }
        let (top, low) = (top / by, low / by);
        (top.abs() <= MOST && low <= MOST).then_some(Self { top, low })
    }

    pub fn whole(top: i128) -> Self {
        Self { top, low: 1 }
    }

    pub fn plus(self, other: Self) -> Option<Self> {
        let top = self.top * other.low + other.top * self.low;
        Self::new(top, self.low * other.low)
    }

    pub fn times(self, other: Self) -> Option<Self> {
        Self::new(self.top * other.top, self.low * other.low)
    }

    pub fn over(self, other: Self) -> Option<Self> {
        Self::new(self.top * other.low, self.low * other.top)
    }

    pub fn minus(self) -> Self {
        Self {
            top: -self.top,
            low: self.low,
        }
    }

    pub fn power(self, times: i64) -> Option<Self> {
        let by = if times < 0 { Self::ONE.over(self)? } else { self };
        (0..times.unsigned_abs().min(200)).try_fold(Self::ONE, |all, _| all.times(by))
    }

    /// The number that gives this one when it is multiplied by itself so many times.
    pub fn root(self, index: u32) -> Option<Self> {
        let whole = |n: i128| {
            let near = (n as f64).powf(1.0 / f64::from(index)).round() as i128;
            let fits = |r: &i128| r.checked_pow(index) == Some(n);
            (near - 1..=near + 1).filter(|r| *r >= 0).find(fits)
        };
        if self.top < 0 {
            return (index % 2 == 1).then(|| self.minus().root(index))?.map(Self::minus);
        }
        Self::new(whole(self.top)?, whole(self.low)?)
    }

    pub fn is_whole(self) -> bool {
        self.low == 1
    }

    /// Whether it ends when it is written with decimals, and soon enough.
    pub fn ends(self) -> bool {
        1_000_000 % self.low == 0
    }

    pub fn value(self) -> f64 {
        self.top as f64 / self.low as f64
    }
}

pub type Id = u32;

/// A part of a formula. It keeps its number for as long as nothing happens to it, which is how the
/// animation knows it again on the next line.
#[derive(Clone, Debug)]
pub struct Node {
    pub id: Id,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Equal,
    Less,
    Most,
    More,
    Least,
    /// The right side is the left one, rounded.
    Near,
    /// The left side is one of the numbers on the right.
    In,
}

impl Sign {
    /// The sign for the same thing with its sides swapped.
    pub fn turned(self) -> Self {
        match self {
            Self::Equal => Self::Equal,
            Self::Less => Self::More,
            Self::Most => Self::Least,
            Self::More => Self::Less,
            Self::Least => Self::Most,
            Self::Near => Self::Near,
            Self::In => Self::In,
        }
    }
}

/// From where a letter goes to a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Both,
    Above,
    Below,
}

/// What stands around a matrix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fence {
    /// Nothing, which is only so while it is being read.
    Bare,
    Round,
    Square,
    /// Bars, which mean its determinant.
    Bars,
}

/// How several things on one line are held together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Joint {
    Items,
    /// One under the other, behind a brace.
    Stack,
    /// Either of them.
    Or,
    /// The same with a sign, for an answer that is only one part of a line.
    Either,
    /// What follows if everything before it is true.
    When,
    /// Both of `1 < x` and `x < 3`, written as one.
    Between,
}

#[derive(Clone, Debug)]
pub enum Kind {
    /// Never below zero, and one that can be written with decimals.
    Num(Q),
    /// Also names with more to them, such as `x_{1}`.
    Var(String),
    /// A letter that is always the same number.
    Fixed(&'static str, f64),
    Add(Vec<Node>),
    Neg(Box<Node>),
    Mul(Vec<Node>),
    /// With a bar between them.
    Div(Box<Node>, Box<Node>),
    /// On one line, with a sign between them.
    Ratio(Box<Node>, Box<Node>),
    Pow(Box<Node>, Box<Node>),
    Root(Box<Node>, u32),
    PlusMinus(Option<Box<Node>>, Box<Node>),
    /// A function of something, such as a sine.
    Call(&'static str, Box<Node>),
    /// A logarithm, its base first. Those everybody has a name for are functions.
    Log(Box<Node>, Box<Node>),
    /// How many ways there are to choose the second number of things out of the first.
    Choose(Box<Node>, Box<Node>),
    /// The derivative by a letter, still to be worked out, and whether it is written as a partial one.
    Slope(Box<Node>, String, bool),
    /// The integral by a letter, still to be worked out, and from where to where it goes.
    Area(Box<Node>, String, Option<Box<[Node; 2]>>),
    /// A sum over the whole numbers a letter goes through, from the first to the last.
    Sum(Box<Node>, String, Box<[Node; 2]>),
    /// What something comes close to when a letter goes to a number.
    Limit(Box<Node>, String, Box<Node>, Side),
    /// What something is at the second value of a letter, less what it is at the first.
    Reach(Box<Node>, String, Box<[Node; 2]>),
    /// A matrix, or a vector if it has only one row or column, and after which column a bar stands.
    Grid(Fence, Option<usize>, Vec<Vec<Node>>),
    /// The products of two vectors, one of them a number and the other a vector.
    Dot(Box<Node>, Box<Node>),
    Cross(Box<Node>, Box<Node>),
    Rel(Sign, Box<Node>, Box<Node>),
    List(Joint, Vec<Node>),
}

use Kind::*;

impl Node {
    pub fn new(kind: Kind) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            kind,
        }
    }

    pub fn var(name: impl Into<String>) -> Self {
        Self::new(Var(name.into()))
    }

    pub fn whole(n: i128) -> Self {
        Self::number(Q::whole(n), false)
    }

    /// A number the way it is written: with a minus before it, with decimals if `decimal` says so
    /// and it has an end, and as a fraction otherwise.
    pub fn number(q: Q, decimal: bool) -> Self {
        if q.top < 0 {
            return Self::number(q.minus(), decimal).minus();
        }
        if q.is_whole() || decimal && q.ends() {
            return Self::new(Num(q));
        }
        Self::over(Self::whole(q.top), Self::whole(q.low))
    }

    pub fn over(top: Self, low: Self) -> Self {
        Self::new(Div(Box::new(top), Box::new(low)))
    }

    pub fn power(base: Self, times: Self) -> Self {
        Self::new(Pow(Box::new(base), Box::new(times)))
    }

    pub fn rel(sign: Sign, left: Self, right: Self) -> Self {
        Self::new(Rel(sign, Box::new(left), Box::new(right)))
    }

    /// The opposite. Two minuses are none.
    pub fn minus(self) -> Self {
        match self.kind {
            Neg(inner) => *inner,
            Num(q) if q == Q::ZERO => self,
            _ => Self::new(Neg(Box::new(self))),
        }
    }

    pub fn sum(mut terms: Vec<Self>) -> Self {
        match terms.len() {
            0 => Self::whole(0),
            1 => terms.remove(0),
            _ => Self::new(Add(terms)),
        }
    }

    pub fn product(mut factors: Vec<Self>) -> Self {
        match factors.len() {
            0 => Self::whole(1),
            1 => factors.remove(0),
            _ => Self::new(Mul(factors)),
        }
    }

    pub fn parts(&self) -> Vec<&Self> {
        match &self.kind {
            Num(_) | Var(_) | Fixed(..) => Vec::new(),
            Add(all) | Mul(all) | List(_, all) => all.iter().collect(),
            Neg(a)
            | Root(a, _)
            | Slope(a, ..)
            | Area(a, _, None)
            | Call(_, a)
            | PlusMinus(None, a) => vec![a],
            Area(a, _, Some(ends)) | Reach(a, _, ends) | Sum(a, _, ends) => {
                vec![a, &ends[0], &ends[1]]
            }
            Limit(a, _, to, _) => vec![a, to],
            Grid(_, _, cells) => cells.iter().flatten().collect(),
            Div(a, b)
            | Dot(a, b)
            | Cross(a, b)
            | Ratio(a, b)
            | Pow(a, b)
            | Log(a, b)
            | Choose(a, b)
            | Rel(_, a, b)
            | PlusMinus(Some(a), b) => vec![a, b],
        }
    }

    /// The same with every part changed. It is still the same thing.
    pub fn with(&self, by: &mut dyn FnMut(&Self) -> Self) -> Self {
        let mut one = |part: &Self| Box::new(by(part));
        let kind = match &self.kind {
            Num(_) | Var(_) | Fixed(..) => self.kind.clone(),
            Neg(a) => Neg(one(a)),
            Root(a, index) => Root(one(a), *index),
            Slope(a, name, partial) => Slope(one(a), name.clone(), *partial),
            Area(a, name, ends) => {
                let ends = ends.as_ref().map(|ends| Box::new([*one(&ends[0]), *one(&ends[1])]));
                Area(one(a), name.clone(), ends)
            }
            Sum(a, name, ends) => {
                let ends = Box::new([*one(&ends[0]), *one(&ends[1])]);
                Sum(one(a), name.clone(), ends)
            }
            Limit(a, name, to, side) => Limit(one(a), name.clone(), one(to), *side),
            Reach(a, name, ends) => {
                let ends = Box::new([*one(&ends[0]), *one(&ends[1])]);
                Reach(one(a), name.clone(), ends)
            }
            Call(name, a) => Call(name, one(a)),
            PlusMinus(a, b) => PlusMinus(a.as_ref().map(|a| one(a)), one(b)),
            Div(a, b) => Div(one(a), one(b)),
            Ratio(a, b) => Ratio(one(a), one(b)),
            Pow(a, b) => Pow(one(a), one(b)),
            Log(a, b) => Log(one(a), one(b)),
            Choose(a, b) => Choose(one(a), one(b)),
            Dot(a, b) => Dot(one(a), one(b)),
            Cross(a, b) => Cross(one(a), one(b)),
            Grid(fence, bar, cells) => {
                let mut row = |row: &Vec<Self>| row.iter().map(&mut *by).collect();
                Grid(*fence, *bar, cells.iter().map(&mut row).collect())
            }
            Rel(sign, a, b) => Rel(*sign, one(a), one(b)),
            Add(all) => Add(all.iter().map(by).collect()),
            Mul(all) => Mul(all.iter().map(by).collect()),
            List(joint, all) => List(*joint, all.iter().map(by).collect()),
        };
        Self { id: self.id, kind }
    }

    pub fn any(&self, is: &dyn Fn(&Self) -> bool) -> bool {
        is(self) || self.parts().into_iter().any(|part| part.any(is))
    }

    pub fn count(&self) -> usize {
        1 + self.parts().into_iter().map(Self::count).sum::<usize>()
    }

    pub fn has(&self, name: &str) -> bool {
        self.any(&|node| matches!(&node.kind, Var(own) if own == name))
    }

    /// Its letters, in the order of the alphabet.
    pub fn letters(&self) -> Vec<String> {
        let mut all = Vec::new();
        self.gather(&mut all);
        all.sort();
        all.dedup();
        all
    }

    fn gather(&self, all: &mut Vec<String>) {
        if let Var(name) = &self.kind {
            all.push(name.clone());
        }
        // A letter that only counts, or goes through the numbers of an area, is none of the outside.
        if let Area(inside, own, Some(_))
        | Reach(inside, own, _)
        | Sum(inside, own, _)
        | Limit(inside, own, ..) = &self.kind
        {
            let mut inner = inside.letters();
            inner.retain(|name| name != own);
            all.extend(inner);
            self.parts()[1..].iter().for_each(|part| part.gather(all));
            return;
        }
        self.parts().into_iter().for_each(|part| part.gather(all));
    }

    /// Its value if it is nothing but a number.
    pub fn plain(&self) -> Option<Q> {
        match &self.kind {
            Num(q) => Some(*q),
            Neg(a) => a.plain().map(Q::minus),
            Div(a, b) => a.plain()?.over(b.plain()?),
            _ => None,
        }
    }

    pub fn is_zero(&self) -> bool {
        matches!(self.kind, Num(Q::ZERO))
    }

    /// Whether a number in it is written with decimals.
    pub fn decimal(&self) -> bool {
        self.any(&|node| matches!(node.kind, Num(q) if !q.is_whole()))
    }

    /// The terms of a sum, or the one there is.
    pub fn terms(&self) -> Vec<Self> {
        match &self.kind {
            Add(all) => all.clone(),
            _ => vec![self.clone()],
        }
    }

    pub fn sides(&self) -> Option<(Sign, &Self, &Self)> {
        match &self.kind {
            Rel(sign, a, b) => Some((*sign, a, b)),
            _ => None,
        }
    }

    /// Two things are the same if they are written the same.
    pub fn key(&self) -> String {
        super::write::plain(self)
    }

    /// Its value for some values of its letters. Nothing if it has a part with no value of its own.
    pub fn value(&self, of: &dyn Fn(&str) -> Option<f64>) -> Option<f64> {
        let go = |node: &Self| node.value(of);
        Some(match &self.kind {
            Num(q) => q.value(),
            Var(name) => of(name)?,
            Fixed(_, value) => *value,
            Add(all) => all.iter().map(go).sum::<Option<f64>>()?,
            Neg(a) => -go(a)?,
            Mul(all) => all.iter().map(go).product::<Option<f64>>()?,
            Div(a, b) | Ratio(a, b) => go(a)? / go(b)?,
            Pow(a, b) => {
                let (base, times) = (go(a)?, go(b)?);
                if base == 0.0 && times <= 0.0 {
                    f64::NAN
                } else {
                    base.powf(times)
                }
            }
            Root(a, index) => {
                let value = go(a)?;
                let root = value.abs().powf(1.0 / f64::from(*index));
                match (value < 0.0, index % 2) {
                    (false, _) => root,
                    (true, 1) => -root,
                    _ => f64::NAN,
                }
            }
            Call(name, a) => called(name, go(a)?),
            Log(a, b) => called("ln", go(b)?) / called("ln", go(a)?),
            Choose(a, b) => counting::chosen(go(a)?, go(b)?),
            Slope(a, name, _) => series::slope(a, name, of)?,
            Area(a, name, Some(ends)) => series::area(a, name, ends, of)?,
            Sum(a, name, ends) => series::total(a, name, ends, of)?,
            Limit(a, name, to, side) => series::limit(a, name, to, *side, of)?,
            PlusMinus(..) | Area(..) | Reach(..) | Rel(..) | List(..) => return None,
            Grid(..) | Dot(..) | Cross(..) => return None,
        })
    }

    /// Puts `new` in the place of the part with this number. The terms of a sum go right into the
    /// sum around it if `splice` says so.
    pub fn swapped(&self, id: Id, new: &Self, splice: bool) -> Self {
        if self.id == id {
            return new.clone();
        }
        let whole = |node: &Self| splice && matches!(node.kind, Add(_));
        match &self.kind {
            Add(all) => {
                let mut terms = Vec::new();
                for one in all {
                    let next = one.swapped(id, new, splice);
                    let own = one.id == id || matches!(&one.kind, Neg(a) if a.id == id);
                    match next.kind {
                        Add(inner) if own && splice => terms.extend(inner),
                        _ => terms.push(next),
                    }
                }
                Self {
                    id: self.id,
                    kind: Add(terms),
                }
            }
            Neg(a) if a.id == id && whole(new) => {
                Self::sum(new.terms().into_iter().map(Self::minus).collect())
            }
            Neg(a) if a.id == id && new.is_zero() => new.clone(),
            // One minus is all there is room for.
            Neg(a) if a.id == id && matches!(new.kind, Neg(_)) => new.clone().minus(),
            _ => self.with(&mut |part| part.swapped(id, new, splice)),
        }
    }
}

/// The value of a function, by the name it has in `read::FUNCTIONS`. Angles are in radians.
fn called(name: &str, of: f64) -> f64 {
    // A number that is not in reach of it has no value there.
    let above = |least: f64| if of > least { of } else { f64::NAN };
    match name {
        "sin" => of.sin(),
        "cos" => of.cos(),
        "tan" => of.tan(),
        "cot" => of.tan().recip(),
        "sec" => of.cos().recip(),
        "csc" => of.sin().recip(),
        "arcsin" => of.asin(),
        "arccos" => of.acos(),
        "arctan" => of.atan(),
        "arccot" => std::f64::consts::FRAC_PI_2 - of.atan(),
        "sinh" => of.sinh(),
        "cosh" => of.cosh(),
        "tanh" => of.tanh(),
        "ln" => above(0.0).ln(),
        "log" => above(0.0).log10(),
        "exp" => of.exp(),
        "abs" => of.abs(),
        "conj" => of,
        "fact" => counting::factorial(of),
        _ => f64::NAN,
    }
}
