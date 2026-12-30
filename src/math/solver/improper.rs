//! Integrals that go on for ever, or up to where what is inside has no value, as limits.

use super::branch::put;
use super::limit::limits;
use super::node::Kind::*;
use super::node::{Node, Q, Side};
use super::simplify::{Stuck, anew};
use super::{Change, End, Story, UNKNOWN};
use crate::interface::i18n::label;

/// A part of the way, and the letter that goes to its open end.
struct Piece {
    ends: [Node; 2],
    /// Which of the ends is open, the letter there, and from which side it comes.
    open: Option<(usize, &'static str, Side)>,
}

/// Whether there is no value to put in at an end.
fn is_open(inside: &Node, name: &str, end: &Node) -> bool {
    end.value(&|_| None).is_some_and(|x| {
        let of = |own: &str| Some(if own == name { x } else { 1.7 });
        x.is_infinite() || inside.value(&of).is_none_or(|value| !value.is_finite())
    })
}

pub(super) fn is_improper(inside: &Node, name: &str, ends: &[Node; 2]) -> bool {
    ends.iter().any(|end| is_open(inside, name, end))
}

/// Somewhere between two open ends where there is a value.
fn middle(inside: &Node, name: &str, ends: &[Node; 2]) -> Option<Node> {
    let [low, high] = ends.each_ref().map(|end| end.value(&|_| None));
    let (low, high) = (low?, high?);
    let own = |end: &Node, by: i128| end.plain()?.plus(Q::whole(by));
    let both = || ends[0].plain()?.plus(ends[1].plain()?)?.over(Q::whole(2));
    let all = [Some(Q::ZERO), own(&ends[0], 1), own(&ends[1], -1), both()];
    let fits = |q: &Q| low < q.value() && q.value() < high;
    let mut all = all.into_iter().flatten().filter(fits).map(|q| Node::number(q, false));
    all.find(|node| !is_open(inside, name, node))
}

fn pieces(inside: &Node, name: &str, ends: &[Node; 2]) -> Option<Vec<Piece>> {
    let open = ends.each_ref().map(|end| is_open(inside, name, end));
    let backwards = ends[0].value(&|_| None)? > ends[1].value(&|_| None)?;
    if backwards {
        return None;
    }
    let letter = |i: usize| {
        let all = if i == 0 { ["a", "c", "s"] } else { ["b", "d", "r"] };
        all.into_iter().find(|own| *own != name && !inside.has(own))
    };
    let piece = |low: &Node, high: &Node, at: usize| {
        let side = match (ends[at].value(&|_| None)?.is_infinite(), at) {
            (true, _) => Side::Both,
            (_, 0) => Side::Above,
            _ => Side::Below,
        };
        Some(Piece { ends: [anew(low), anew(high)], open: Some((at, letter(at)?, side)) })
    };
    if open == [true, true] {
        let middle = middle(inside, name, ends)?;
        return Some(vec![piece(&ends[0], &middle, 0)?, piece(&middle, &ends[1], 1)?]);
    }
    Some(vec![piece(&ends[0], &ends[1], usize::from(open[1]))?])
}

/// The limits of something that is made for each piece from where it begins and ends.
fn around(pieces: &[Piece], make: &dyn Fn([Node; 2]) -> Node) -> Node {
    let all = pieces.iter().map(|piece| {
        let mut ends = piece.ends.each_ref().map(anew);
        let Some((at, letter, side)) = piece.open else {
            return make(ends);
        };
        let to = std::mem::replace(&mut ends[at], Node::var(letter));
        Node::new(Limit(Box::new(make(ends)), letter.into(), Box::new(to), side))
    });
    Node::sum(all.collect())
}

/// Goes on from an integral with open ends. `own` has worked out the one without any.
pub(super) fn improper(
    story: &mut Story,
    inside: &Node,
    name: &str,
    ends: &[Node; 2],
    own: Story,
) -> Result<End, Stuck> {
    let mut pieces = pieces(inside, name, ends).ok_or(label(UNKNOWN))?;
    let area = |ends: [Node; 2]| {
        Node::new(Area(Box::new(anew(inside)), name.into(), Some(Box::new(ends))))
    };
    if pieces.len() > 1 {
        let open: Vec<_> = pieces.iter_mut().map(|piece| piece.open.take()).collect();
        story.add(
            around(&pieces, &area),
            Vec::new(),
            tr!("solve.improper.cut_it_in_two"),
            tr!("solve.improper.one_open_end_each"),
        );
        pieces.iter_mut().zip(open).for_each(|(piece, open)| piece.open = open);
    }
    story.add(
        around(&pieces, &area),
        Vec::new(),
        tr!("solve.improper.write_it_as_a_limit"),
        tr!("solve.improper.stop_before_the_end"),
    );
    for change in own.all {
        let after = around(&pieces, &|ends| {
            Node::new(Reach(Box::new(anew(&change.after)), name.into(), Box::new(ends)))
        });
        story.push(Change { after, groups: Vec::new(), ..change });
    }
    let key = Node::var(name).key();
    let after = around(&pieces, &|ends| {
        let [low, high] = ends.map(|end| anew(&put(&own.now, &key, &end)));
        Node::sum(vec![high, low.minus()])
    });
    story.add(
        after,
        Vec::new(),
        tr!("solve.area.put_in_the_limits"),
        tr!("solve.area.upper_less_lower"),
    );
    let end = limits(story)?;
    let endless = story.now.any(&|node| matches!(node.kind, Fixed(_, size) if size.is_infinite()));
    Ok(match end {
        End::Done(_) if endless => End::Done(Some(tr!("solve.improper.it_diverges").into())),
        end => end,
    })
}
