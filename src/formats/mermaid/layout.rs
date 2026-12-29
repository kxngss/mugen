//! Places for the nodes of a diagram, in ranks: every edge goes on to a later rank, nodes of a
//! rank are ordered so that few edges cross, and each lies close to what it is joined to. A group
//! is laid out by itself and then takes part as one large node.

use super::{Chart, End, Fault, Read, Way};
use std::collections::HashMap;

type P = [f64; 2];

/// Room between ranks, between nodes of a rank, and between a group's edge and what is in it.
const RANKS: f64 = 52.0;
const NODES: f64 = 36.0;
const ROOM: f64 = 24.0;
/// The height of a group's name.
const TITLE: f64 = 30.0;
/// The most places that edges over several ranks are kept free at.
const MOST: usize = 20_000;

pub struct Laid {
    /// The middles of the nodes.
    pub nodes: Vec<P>,
    pub groups: Vec<[f64; 4]>,
    /// About where the words of each edge have room.
    pub labels: Vec<Option<P>>,
    /// Where each edge holds on to its ends, as shares of their boxes.
    pub sides: Vec<[P; 2]>,
}

/// What is in one group, from its top left corner on.
#[derive(Default)]
struct Level {
    size: P,
    nodes: Vec<(usize, P)>,
    groups: Vec<(usize, [f64; 4])>,
    labels: Vec<(usize, P)>,
    /// The edges that go against the way, and the way itself.
    edges: Vec<(usize, bool)>,
    ways: Vec<(usize, Way)>,
}

pub fn lay(chart: &Chart, sizes: &[P], words: &[P]) -> Read<Laid> {
    let level = level(chart, sizes, words, None, chart.way)?;
    let mut laid = Laid {
        nodes: vec![[0.0; 2]; chart.nodes.len()],
        groups: vec![[0.0; 4]; chart.groups.len()],
        labels: vec![None; chart.edges.len()],
        sides: Vec::new(),
    };
    for (i, at) in level.nodes {
        laid.nodes[i] = at;
    }
    for (g, rect) in level.groups {
        laid.groups[g] = rect;
    }
    for (e, at) in level.labels {
        laid.labels[e] = Some(at);
    }
    let backs: HashMap<usize, bool> = level.edges.into_iter().collect();
    let ways: HashMap<usize, Way> = level.ways.into_iter().collect();
    // Edges between the same two things take turns at their sides.
    let mut met: HashMap<[End; 2], usize> = HashMap::new();
    for (i, edge) in chart.edges.iter().enumerate() {
        let way = ways.get(&i).copied().unwrap_or(chart.way);
        let [a, b] = edge.ends;
        let across = if way.level() { [0.0, 0.5] } else { [0.5, 0.0] };
        let out = way.out();
        if a == b {
            laid.sides.push([across, out]);
            continue;
        }
        let pair = if met.contains_key(&[b, a]) { [b, a] } else { [a, b] };
        let turn = met.entry(pair).or_default();
        *turn += 1;
        let back = backs.get(&i).copied().unwrap_or(false);
        laid.sides.push(match (back, *turn) {
            (false, 1) => [out, out.map(|v| -v)],
            (true, 1) | (_, 2) => [across; 2],
            (_, 3) => [across.map(|v| -v); 2],
            // More of them than there are sides stand next to each other.
            (_, turn) => {
                let by = (turn as f64 - 3.0).min(8.0) * 0.05;
                let beside = |v: P| [0, 1].map(|k| v[k] + across[k] * 2.0 * by);
                let ends = [beside(out), beside(out.map(|v| -v))];
                if back { [ends[1], ends[0]] } else { ends }
            }
        });
    }
    Ok(laid)
}

/// The group an end is in, or the one around it if it is a group itself.
fn around(chart: &Chart, end: End) -> Option<usize> {
    match end {
        End::Node(i) => chart.nodes[i].group,
        End::Group(g) => chart.groups[g].parent,
    }
}

/// What of `group` holds an end, if any of it does.
fn within(chart: &Chart, mut end: End, group: Option<usize>) -> Option<End> {
    loop {
        match around(chart, end) {
            own if own == group => return Some(end),
            Some(outer) => end = End::Group(outer),
            None => return None,
        }
    }
}

fn level(
    chart: &Chart,
    sizes: &[P],
    words: &[P],
    group: Option<usize>,
    way: Way,
) -> Read<Level> {
    // Nodes and groups in the order they were named in.
    let mut items: Vec<End> = Vec::new();
    items.extend((0..chart.nodes.len()).map(End::Node).filter(|e| around(chart, *e) == group));
    items.extend((0..chart.groups.len()).map(End::Group).filter(|e| around(chart, *e) == group));
    let mut inner: HashMap<usize, Level> = HashMap::new();
    let mut size = Vec::new();
    for item in &items {
        size.push(match *item {
            End::Node(i) => sizes[i],
            End::Group(g) => {
                let way = chart.groups[g].way.unwrap_or(way);
                let own = level(chart, sizes, words, Some(g), way)?;
                let named = chart.groups[g].words.chars().count() as f64 * 9.0;
                let size = [
                    (own.size[0] + 2.0 * ROOM).max(named.min(320.0) + 2.0 * ROOM),
                    own.size[1] + 2.0 * ROOM + TITLE,
                ];
                inner.insert(g, own);
                size
            }
        });
    }

    let places: HashMap<End, usize> = items.iter().enumerate().map(|(i, e)| (*e, i)).collect();
    let mut out = Level::default();
    let mut links = Vec::new();
    for (i, edge) in chart.edges.iter().enumerate() {
        let [a, b] = edge.ends.map(|end| within(chart, end, group).and_then(|e| places.get(&e)));
        if let (Some(a), Some(b)) = (a, b)
            && a != b
        {
            links.push(Link {
                edge: i,
                ends: [*a, *b],
                long: edge.long,
                words: words[i],
            });
        }
    }
    // Along the way first and across it second.
    let turned = |[x, y]: P| if way.level() { [x, y] } else { [y, x] };
    let boxes: Vec<P> = size.iter().map(|s| turned(*s)).collect();
    for link in &mut links {
        link.words = turned(link.words);
    }
    let (all, labels, backs, total) = ranked(&boxes, &links)?;
    let placed = |[along, over]: P| {
        let along = match way {
            Way::Down | Way::Right => along,
            Way::Up | Way::Left => total[0] - along,
        };
        turned([along, over])
    };
    out.size = turned(total);
    for (link, back) in links.iter().zip(backs) {
        out.edges.push((link.edge, back));
        out.ways.push((link.edge, way));
    }
    for (link, at) in links.iter().zip(labels) {
        if let Some(at) = at {
            out.labels.push((link.edge, placed(at)));
        }
    }
    for (item, (at, size)) in items.iter().zip(all.into_iter().zip(size)) {
        let at = placed(at);
        match *item {
            End::Node(i) => out.nodes.push((i, at)),
            End::Group(g) => {
                let [l, t] = [at[0] - size[0] / 2.0, at[1] - size[1] / 2.0];
                out.groups.push((g, [l, t, l + size[0], t + size[1]]));
                let Some(own) = inner.remove(&g) else {
                    continue;
                };
                let by = [at[0] - own.size[0] / 2.0, t + ROOM + TITLE];
                let moved = |p: P| [p[0] + by[0], p[1] + by[1]];
                out.nodes.extend(own.nodes.into_iter().map(|(i, p)| (i, moved(p))));
                out.labels.extend(own.labels.into_iter().map(|(i, p)| (i, moved(p))));
                let rects = own.groups.into_iter().map(|(g, [l, t, r, b])| {
                    let ([l, t], [r, b]) = (moved([l, t]), moved([r, b]));
                    (g, [l, t, r, b])
                });
                out.groups.extend(rects);
                out.edges.extend(own.edges);
                out.ways.extend(own.ways);
            }
        }
    }
    Ok(out)
}

struct Link {
    edge: usize,
    ends: [usize; 2],
    long: usize,
    words: P,
}

/// The middles of the boxes and of the words, which links go against the way, and how much room
/// it all takes.
type Ranked = (Vec<P>, Vec<Option<P>>, Vec<bool>, P);

/// Puts boxes in ranks. Everything is along the way first and across it second.
fn ranked(boxes: &[P], links: &[Link]) -> Read<Ranked> {
    let count = boxes.len();
    let mut next: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (i, link) in links.iter().enumerate() {
        next[link.ends[0]].push(i);
    }
    // What leads back to where one came from is turned around.
    let mut backs = vec![false; links.len()];
    let mut order = Vec::with_capacity(count);
    let mut state = vec![0u8; count];
    for start in 0..count {
        if state[start] != 0 {
            continue;
        }
        state[start] = 1;
        let mut path = vec![(start, 0)];
        while let Some((at, step)) = path.last_mut() {
            let Some(link) = next[*at].get(*step).copied() else {
                state[*at] = 2;
                order.push(*at);
                path.pop();
                continue;
            };
            *step += 1;
            let to = links[link].ends[1];
            match state[to] {
                0 => {
                    state[to] = 1;
                    path.push((to, 0));
                }
                1 => backs[link] = true,
                _ => {}
            }
        }
    }
    order.reverse();
    // Words get a rank of their own between those of the boxes.
    let worded = links.iter().any(|link| link.words[0] > 0.0);
    let times = if worded { 2 } else { 1 };
    let ends = |i: usize| {
        let [a, b] = links[i].ends;
        if backs[i] { [b, a] } else { [a, b] }
    };
    let mut after: Vec<Vec<(usize, usize)>> = vec![Vec::new(); count];
    let mut entered = vec![false; count];
    for (i, link) in links.iter().enumerate() {
        let [a, b] = ends(i);
        after[a].push((b, link.long * times));
        entered[b] = true;
    }
    // Turned around, an edge may lead to what was left earlier, so the order is made anew.
    let mut waiting = vec![0usize; count];
    after.iter().flatten().for_each(|(b, _)| waiting[*b] += 1);
    let mut ready: Vec<usize> = order.iter().rev().copied().filter(|i| waiting[*i] == 0).collect();
    let mut rank = vec![0usize; count];
    let mut sorted = Vec::with_capacity(count);
    while let Some(a) = ready.pop() {
        sorted.push(a);
        for (b, long) in &after[a] {
            rank[*b] = rank[*b].max(rank[a] + long);
            waiting[*b] -= 1;
            if waiting[*b] == 0 {
                ready.push(*b);
            }
        }
    }
    // What nothing leads to moves up to what it leads to.
    for a in sorted.iter().rev().copied().filter(|a| !entered[*a]) {
        if let Some(least) = after[a].iter().map(|(b, long)| rank[*b] - long).min() {
            rank[a] = least;
        }
    }

    // Long edges get a place in every rank they go through.
    let depth = rank.iter().max().map_or(0, |r| r + 1);
    let mut spots: Vec<P> = boxes.to_vec();
    let mut ranks: Vec<Vec<usize>> = vec![Vec::new(); depth];
    for i in &sorted {
        ranks[rank[*i]].push(*i);
    }
    let mut near: Vec<[Vec<usize>; 2]> = vec![Default::default(); count];
    let mut labels = vec![None; links.len()];
    for (i, link) in links.iter().enumerate() {
        let [a, b] = ends(i);
        let mut last = a;
        let middle = (rank[a] + rank[b]) / 2;
        for r in rank[a] + 1..rank[b] {
            let spot = spots.len();
            let named = r == middle && link.words[0] > 0.0;
            spots.push(if named { link.words.map(|v| v + 12.0) } else { [0.0, 4.0] });
            if named {
                labels[i] = Some(spot);
            }
            near.push(Default::default());
            ranks[r].push(spot);
            near[last][1].push(spot);
            near[spot][0].push(last);
            last = spot;
        }
        near[last][1].push(b);
        near[b][0].push(last);
        if spots.len() > MOST {
            return Err(Fault::Large);
        }
    }
    ordered(&mut ranks, &near);

    let over = across(&ranks, &near, &spots);
    let mut along = vec![0.0; spots.len()];
    let mut top = 0.0;
    for (r, row) in ranks.iter().enumerate() {
        let thick = row.iter().map(|i| spots[*i][0]).fold(0.0, f64::max);
        if r > 0 {
            top += RANKS / times as f64;
        }
        row.iter().for_each(|i| along[*i] = top + thick / 2.0);
        top += thick;
    }
    let edge = |sign: f64| {
        let ends = spots.iter().zip(&over).map(|(size, at)| (at + sign * size[1] / 2.0) * sign);
        ends.reduce(f64::max).unwrap_or(0.0) * sign
    };
    let (low, high) = (edge(-1.0), edge(1.0));
    let at = |i: usize| [along[i], over[i] - low];
    let labels = labels.into_iter().map(|spot| spot.map(at)).collect();
    Ok(((0..count).map(at).collect(), labels, backs, [top, high - low]))
}

/// Orders the ranks so that few edges cross.
fn ordered(ranks: &mut Vec<Vec<usize>>, near: &[[Vec<usize>; 2]]) {
    let mut place = vec![0usize; near.len()];
    let mark = |ranks: &[Vec<usize>], place: &mut [usize]| {
        for row in ranks {
            row.iter().enumerate().for_each(|(k, i)| place[*i] = k);
        }
    };
    mark(ranks, &mut place);
    let mut best = (crossings(ranks, near, &place), ranks.clone());
    for sweep in 0..12 {
        if best.0 == 0 {
            break;
        }
        // Down along what leads to each, and back up along what it leads to.
        let down = sweep % 2 == 0;
        let count = ranks.len();
        for k in 1..count {
            let r = if down { k } else { count - 1 - k };
            let side = usize::from(!down);
            let aim = |i: usize| {
                let to = &near[i][side];
                let sum: usize = to.iter().map(|j| place[*j]).sum();
                match to.len() {
                    0 => place[i] as f64,
                    n => sum as f64 / n as f64,
                }
            };
            let mut row: Vec<(f64, usize)> = ranks[r].iter().map(|i| (aim(*i), *i)).collect();
            row.sort_by(|a, b| a.0.total_cmp(&b.0));
            ranks[r] = row.into_iter().map(|(_, i)| i).collect();
            for (k, i) in ranks[r].iter().enumerate() {
                place[*i] = k;
            }
        }
        let crossed = crossings(ranks, near, &place);
        if crossed < best.0 {
            best = (crossed, ranks.clone());
        }
    }
    *ranks = best.1;
}

/// How many edges cross between neighbouring ranks.
fn crossings(ranks: &[Vec<usize>], near: &[[Vec<usize>; 2]], place: &[usize]) -> usize {
    let mut all = 0;
    for (r, row) in ranks.iter().enumerate().take(ranks.len().saturating_sub(1)) {
        // Counts how many ends lie further on than each, in a tree of sums.
        let wide = ranks[r + 1].len();
        let mut sums = vec![0usize; wide + 1];
        let mut seen = 0;
        for i in row {
            let mut ends: Vec<usize> = near[*i][1].iter().map(|j| place[*j]).collect();
            ends.sort_unstable();
            for end in &ends {
                let (mut k, mut before) = (end + 1, 0);
                while k > 0 {
                    before += sums[k];
                    k &= k - 1;
                }
                all += seen - before;
            }
            for end in &ends {
                let mut k = end + 1;
                while k <= wide {
                    sums[k] += 1;
                    k += k & k.wrapping_neg();
                }
                seen += 1;
            }
        }
    }
    all
}

/// Where everything lies across the way: close to what it is joined to, in order and apart.
fn across(ranks: &[Vec<usize>], near: &[[Vec<usize>; 2]], spots: &[P]) -> Vec<f64> {
    let mut at = vec![0.0; spots.len()];
    let gap = |a: usize, b: usize| {
        // Two edges may run closer to each other than two boxes.
        let thin = |i: usize| spots[i][0] == 0.0;
        let room = if thin(a) && thin(b) { NODES / 2.0 } else { NODES };
        (spots[a][1] + spots[b][1]) / 2.0 + room
    };
    for row in ranks {
        let mut from = 0.0;
        for (k, i) in row.iter().enumerate() {
            if k > 0 {
                from += gap(row[k - 1], *i);
            }
            at[*i] = from;
        }
        let half = from / 2.0;
        row.iter().for_each(|i| at[*i] -= half);
    }
    let count = ranks.len();
    for sweep in 0..16 {
        for k in 0..count {
            let r = if sweep % 2 == 0 { k } else { count - 1 - k };
            let row = &ranks[r];
            // One side at a time pulls long chains straight, and both of them settle the rest.
            let sides: &[usize] = match (sweep < 12, sweep % 2) {
                (true, 0) => &[0],
                (true, _) => &[1],
                _ => &[0, 1],
            };
            let aims: Vec<(f64, f64)> = (row.iter())
                .map(|i| {
                    let to: Vec<usize> =
                        sides.iter().flat_map(|s| near[*i][*s].iter().copied()).collect();
                    if to.is_empty() {
                        return (at[*i], 0.1);
                    }
                    (to.iter().map(|j| at[*j]).sum::<f64>() / to.len() as f64, 1.0)
                })
                .collect();
            let mut ahead = vec![0.0; row.len()];
            for k in 1..row.len() {
                ahead[k] = ahead[k - 1] + gap(row[k - 1], row[k]);
            }
            for (k, v) in apart(&aims, &ahead).into_iter().enumerate() {
                at[row[k]] = v;
            }
        }
    }
    at
}

/// The places closest to `aims` that keep their order and the room in `ahead`. What would get in
/// each other's way moves as one.
fn apart(aims: &[(f64, f64)], ahead: &[f64]) -> Vec<f64> {
    let mut blocks: Vec<(f64, f64, usize)> = Vec::new();
    for ((aim, weight), ahead) in aims.iter().zip(ahead) {
        let mut block = (aim - ahead, *weight, 1);
        while let Some(last) = blocks.last().filter(|last| last.0 > block.0) {
            let sum = last.1 + block.1;
            block = ((last.0 * last.1 + block.0 * block.1) / sum, sum, last.2 + block.2);
            blocks.pop();
        }
        blocks.push(block);
    }
    let all = blocks.into_iter().flat_map(|(at, _, count)| std::iter::repeat_n(at, count));
    all.zip(ahead).map(|(at, ahead)| at + ahead).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_wants_the_same_place_shares_it() {
        assert_eq!(apart(&[(0.0, 1.0), (0.0, 1.0)], &[0.0, 10.0]), [-5.0, 5.0]);
        assert_eq!(apart(&[(0.0, 1.0), (50.0, 1.0)], &[0.0, 10.0]), [0.0, 50.0]);
    }

    #[test]
    fn crossings_are_counted_and_undone() {
        let near = [
            [vec![], vec![3]],
            [vec![], vec![2]],
            [vec![1], vec![]],
            [vec![0], vec![]],
        ];
        let mut ranks = vec![vec![0, 1], vec![2, 3]];
        assert_eq!(crossings(&ranks, &near, &[0, 1, 0, 1]), 1);
        ordered(&mut ranks, &near);
        assert_eq!(ranks[1], [3, 2]);
    }
}
