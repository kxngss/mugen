//! The words on a line: where they lie along it, and the gap it leaves for them.

use super::{Look, ShapeBody, distance};
use crate::object::frame::Frame;
use crate::object::text::parts::Parts;
use crate::tools::field::choices;

type P = [f64; 2];

choices!(
    /// Where words lie from the line they are on.
    Side { On = "On the line", Above = "Above the line", Below = "Below the line" }
);

/// Room between words and their line.
const ROOM: f64 = 4.0;

/// Words with their looks, and how large they came out.
pub(super) type Measured = Option<(String, Parts, crate::object::text::Look, P)>;

/// The point `share` of the way along, and the way the line goes there.
pub fn along(points: &[P], share: f64) -> Option<(P, P)> {
    let total: f64 = points.windows(2).map(|p| distance(p[0], p[1])).sum();
    let mut left = total * share.clamp(0.0, 1.0).max(0.0);
    let mut last = None;
    for pair in points.windows(2) {
        let length = distance(pair[0], pair[1]);
        if length < 1e-9 {
            continue;
        }
        let way = [0, 1].map(|i| (pair[1][i] - pair[0][i]) / length);
        if left <= length {
            return Some(([0, 1].map(|i| pair[0][i] + way[i] * left), way));
        }
        left -= length;
        last = Some((pair[1], way));
    }
    last.or_else(|| points.first().map(|p| (*p, [1.0, 0.0])))
}

/// How much of the way lies before the point of a line that is closest to `at`.
pub fn nearest(points: &[P], at: P) -> f64 {
    let (mut before, mut best) = (0.0, (f64::INFINITY, 0.0));
    for pair in points.windows(2) {
        let length = distance(pair[0], pair[1]);
        let way = [0, 1].map(|i| pair[1][i] - pair[0][i]);
        let part = (0..2).map(|i| (at[i] - pair[0][i]) * way[i]).sum::<f64>();
        let part = (part / (length * length).max(1e-12)).clamp(0.0, 1.0);
        let away = distance(at, [0, 1].map(|i| pair[0][i] + way[i] * part));
        if away < best.0 {
            best = (away, before + part * length);
        }
        before += length;
    }
    best.1 / before.max(1e-9)
}

/// What is left of a line outside of a box around `center`.
fn cut(points: &[P], center: P, half: P) -> Vec<Vec<P>> {
    let mut all: Vec<Vec<P>> = Vec::new();
    let mut now: Vec<P> = Vec::new();
    for pair in points.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        // The stretch of the segment in the box.
        let (mut from, mut to) = (0.0_f64, 1.0_f64);
        for i in 0..2 {
            let way = b[i] - a[i];
            let [low, high] = [center[i] - half[i] - a[i], center[i] + half[i] - a[i]];
            if way.abs() < 1e-9 {
                if low > 0.0 || high < 0.0 {
                    to = -1.0;
                }
                continue;
            }
            let [s, t] = [low / way, high / way];
            (from, to) = (from.max(s.min(t)), to.min(s.max(t)));
        }
        let at = |t: f64| [0, 1].map(|i| a[i] + (b[i] - a[i]) * t);
        if now.is_empty() {
            now.push(a);
        }
        if from >= to {
            now.push(b);
            continue;
        }
        if from > 0.0 {
            now.push(at(from));
        }
        all.push(std::mem::take(&mut now));
        if to < 1.0 {
            now.extend([at(to), b]);
        }
    }
    all.push(now);
    all.retain(|line| line.len() > 1);
    all
}

impl ShapeBody {
    /// How large the words on a line are.
    fn measured(&self) -> P {
        let mut kept = self.measured.lock().unwrap_or_else(|e| e.into_inner());
        let look = &self.look.text;
        if let Some((words, parts, of, size)) = &*kept
            && *words == self.words
            && *parts == self.parts
            && of == look
        {
            return *size;
        }
        let size = look.measure(&self.words, &self.parts, None);
        *kept = Some((self.words.clone(), self.parts.clone(), look.clone(), size));
        size
    }

    /// The way the words on a line lie along, around the middle of its frame.
    pub fn track(&self, size: P) -> Vec<P> {
        let flat = self.flat(size, 1.0);
        flat.runs.first().map_or(Vec::new(), |run| run.points.clone())
    }

    /// Where the words on a line go.
    pub(super) fn label_frame(&self, frame: &Frame) -> Frame {
        let words = self.measured();
        let Look {
            label_at,
            label_side,
            width,
            text,
            ..
        } = &self.look;
        let (at, way) =
            along(&self.track(frame.size), label_at / 100.0).unwrap_or(([0.0; 2], [1.0, 0.0]));
        // Off the line to the side that is up, or left where there is none.
        let flip = frame.flip.map(|f| if f { -1.0 } else { 1.0 });
        let mut up = [way[1] * flip[1], -way[0] * flip[0]];
        if up[1] > 1e-6 || up[1].abs() <= 1e-6 && up[0] > 0.0 {
            up = up.map(|v| -v);
        }
        let away = (0..2).map(|i| (words[i] / 2.0 * up[i]).abs()).sum::<f64>() + width / 2.0 + ROOM;
        let away = match label_side {
            Side::On => 0.0,
            Side::Above => away,
            Side::Below => -away,
        };
        Frame {
            center: frame.to_world([0, 1].map(|i| at[i] + up[i] * flip[i] * away)),
            size: words.map(|v| v + 2.0 * text.padding),
            angle: frame.angle,
            flip: [false; 2],
        }
    }

    /// The line as it is drawn, with a gap where words stand on it. None without such a gap.
    pub fn parted(&self, frame: &Frame, points: &[P]) -> Option<Vec<Vec<P>>> {
        if !self.entry.is_path() || self.words.is_empty() || self.look.label_side != Side::On {
            return None;
        }
        let center = frame.to_local(self.label_frame(frame).center);
        Some(cut(points, center, self.measured().map(|v| v / 2.0 + ROOM)))
    }

    /// How far the words on a line reach past its frame.
    pub(super) fn label_reach(&self, frame: &Frame) -> f64 {
        let label = self.label_frame(frame);
        let center = frame.to_local(label.center);
        let past = |i: usize| center[i].abs() + (label.size[i] - frame.size[i]) / 2.0;
        past(0).max(past(1)).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::shape::{Look, entry};

    fn line(side: Side, at: f64) -> (ShapeBody, Frame) {
        let look = Look {
            label_side: side,
            label_at: at,
            ..Look::default()
        };
        let mut body = ShapeBody::new(entry("line"), look);
        let mut frame = Frame::default();
        body.place(&mut frame, &[[0.0, 0.0], [400.0, 0.0]]);
        body.words = "yes".into();
        (body, frame)
    }

    #[test]
    fn words_lie_along_and_beside_the_line() {
        let place = |side, at| {
            let (body, frame) = line(side, at);
            body.text_frame(&frame).center
        };
        assert!(distance(place(Side::On, 50.0), [200.0, 0.0]) < 1e-6);
        let above = place(Side::Above, 25.0);
        assert!((above[0] - 100.0).abs() < 1e-6 && above[1] < -4.0);
        assert!(place(Side::Below, 25.0)[1] > 4.0);
    }

    #[test]
    fn a_line_leaves_room_for_words_on_it() {
        let (body, frame) = line(Side::On, 50.0);
        let track = body.track(frame.size);
        assert_eq!(body.parted(&frame, &track).unwrap().len(), 2);
        assert!(line(Side::Above, 50.0).0.parted(&frame, &track).is_none());
        let bent = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]];
        assert_eq!(cut(&bent, [10.0, 0.0], [2.0, 2.0]).len(), 2);
        assert_eq!(cut(&bent, [50.0, 0.0], [2.0, 2.0]), [bent.to_vec()]);
        assert!(cut(&bent, [5.0, 5.0], [50.0, 50.0]).is_empty());
    }

    #[test]
    fn the_nearest_place_is_a_share_of_the_way() {
        let bent = [[0.0, 0.0], [10.0, 0.0], [10.0, 30.0]];
        assert!((nearest(&bent, [14.0, 10.0]) - 0.5).abs() < 1e-9);
        assert_eq!(along(&bent, 0.5).unwrap().0, [10.0, 10.0]);
    }
}
