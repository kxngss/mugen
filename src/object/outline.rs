//! Outlines of shapes as lines and curves, with their straight corners rounded, broken down to
//! points.

type P = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Line(P),
    Cubic(P, P, P),
}

impl Seg {
    fn end(&self) -> P {
        match *self {
            Self::Line(p) | Self::Cubic(_, _, p) => p,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Contour {
    pub start: P,
    pub segs: Vec<Seg>,
    pub closed: bool,
}

/// Closed contours are filled and stroked, open ones only stroked. Fills use the even-odd rule.
#[derive(Clone, Debug, Default)]
pub struct Outline(pub Vec<Contour>);

/// Points along one contour.
#[derive(Clone, Debug)]
pub struct Run {
    pub points: Vec<P>,
    pub closed: bool,
}

impl Outline {
    pub fn m(mut self, x: f64, y: f64) -> Self {
        self.0.push(Contour {
            start: [x, y],
            segs: Vec::new(),
            closed: false,
        });
        self
    }

    fn push(mut self, seg: Seg) -> Self {
        if let Some(contour) = self.0.last_mut() {
            contour.segs.push(seg);
        }
        self
    }

    pub fn l(self, x: f64, y: f64) -> Self {
        self.push(Seg::Line([x, y]))
    }

    pub fn c(self, a: P, b: P, to: P) -> Self {
        self.push(Seg::Cubic(a, b, to))
    }

    pub fn z(mut self) -> Self {
        if let Some(contour) = self.0.last_mut() {
            contour.closed = true;
        }
        self
    }

    pub fn poly(self, points: &[P]) -> Self {
        let mut points = points.iter();
        let Some(&[x, y]) = points.next() else {
            return self;
        };
        points.fold(self.m(x, y), |o, &[x, y]| o.l(x, y)).z()
    }

    /// An arc in degrees, clockwise from +x. It joins on to an open contour, or starts one.
    pub fn arc(mut self, c: P, r: P, from: f64, to: f64) -> Self {
        let at = |deg: f64| {
            let (sin, cos) = deg.to_radians().sin_cos();
            [c[0] + r[0] * cos, c[1] + r[1] * sin]
        };
        let [x, y] = at(from);
        self = if self.0.last().is_some_and(|c| !c.closed) {
            self.l(x, y)
        } else {
            self.m(x, y)
        };
        let steps = ((to - from).abs() / 90.0).ceil().max(1.0);
        let step = (to - from) / steps;
        let k = 4.0 / 3.0 * (step.to_radians() / 4.0).tan();
        for i in 0..steps as u32 {
            let (a, b) = (from + step * f64::from(i), from + step * f64::from(i + 1));
            let (sa, ca) = a.to_radians().sin_cos();
            let (sb, cb) = b.to_radians().sin_cos();
            let (p, q) = (at(a), at(b));
            self = self.c(
                [p[0] - k * r[0] * sa, p[1] + k * r[1] * ca],
                [q[0] + k * r[0] * sb, q[1] - k * r[1] * cb],
                q,
            );
        }
        self
    }

    pub fn ellipse(self, c: P, r: P) -> Self {
        self.arc(c, r, 0.0, 360.0).z()
    }

    pub fn map(mut self, place: impl Fn(P) -> P) -> Self {
        for contour in &mut self.0 {
            contour.start = place(contour.start);
            for seg in &mut contour.segs {
                *seg = match *seg {
                    Seg::Line(p) => Seg::Line(place(p)),
                    Seg::Cubic(a, b, p) => Seg::Cubic(place(a), place(b), place(p)),
                };
            }
        }
        self
    }

    /// Stretches it so it exactly fills `w` by `h`.
    pub fn fit(self, w: f64, h: f64) -> Self {
        let runs = self.flatten(0.01);
        let Some([l, t, r, b]) = super::frame::around(runs.iter().flat_map(|run| run.points.clone()))
        else {
            return self;
        };
        let by = [w / (r - l).max(1e-9), h / (b - t).max(1e-9)];
        self.map(|[x, y]| [(x - l) * by[0], (y - t) * by[1]])
    }

    /// Path data with absolute M, L, H, V, C and Z only.
    pub fn svg(data: &str) -> Self {
        let mut outline = Self::default();
        let mut at = [0.0; 2];
        let bytes = data.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let command = bytes[i];
            i += 1;
            let from = i;
            while i < bytes.len() && !bytes[i].is_ascii_alphabetic() {
                i += 1;
            }
            let numbers: Vec<f64> = data[from..i]
                .split([' ', ','])
                .filter_map(|n| n.parse().ok())
                .collect();
            match command {
                b'H' | b'V' => {
                    for n in numbers {
                        at[usize::from(command == b'V')] = n;
                        outline = outline.l(at[0], at[1]);
                    }
                }
                b'C' => {
                    for n in numbers.chunks_exact(6) {
                        at = [n[4], n[5]];
                        outline = outline.c([n[0], n[1]], [n[2], n[3]], at);
                    }
                }
                b'Z' => {
                    outline = outline.z();
                    if let Some(contour) = outline.0.last() {
                        at = contour.start;
                    }
                }
                _ => {
                    for (k, n) in numbers.chunks_exact(2).enumerate() {
                        at = [n[0], n[1]];
                        outline = if command == b'M' && k == 0 {
                            outline.m(at[0], at[1])
                        } else {
                            outline.l(at[0], at[1])
                        };
                    }
                }
            }
        }
        outline
    }

    /// Rounds every corner between two straight edges.
    pub fn round(&mut self, radius: f64) {
        if radius <= 0.0 {
            return;
        }
        for contour in &mut self.0 {
            // A closing edge of its own makes every corner alike.
            if contour.closed {
                let end = contour.segs.last().map_or(contour.start, Seg::end);
                if distance(end, contour.start) > 1e-9 {
                    contour.segs.push(Seg::Line(contour.start));
                }
            }
            let n = contour.segs.len();
            let from = |i: usize| {
                if i == 0 {
                    contour.start
                } else {
                    contour.segs[i - 1].end()
                }
            };
            // The corner at the end of each edge: where it is cut, before and after, and handles.
            let corner = |i: usize| -> Option<[P; 4]> {
                let j = if i + 1 < n {
                    i + 1
                } else if contour.closed {
                    0
                } else {
                    return None;
                };
                let (Seg::Line(v), Seg::Line(next)) = (contour.segs[i], contour.segs[j]) else {
                    return None;
                };
                let (a, b) = (distance(from(i), v), distance(v, next));
                if a < 1e-9 || b < 1e-9 {
                    return None;
                }
                let u = [0, 1].map(|k| (v[k] - from(i)[k]) / a);
                let w = [0, 1].map(|k| (next[k] - v[k]) / b);
                let turn = (u[0] * w[1] - u[1] * w[0])
                    .atan2(u[0] * w[0] + u[1] * w[1])
                    .abs();
                if !(0.02..3.12).contains(&turn) {
                    return None;
                }
                let cut = (radius * (turn / 2.0).tan()).min(a.min(b) / 2.0);
                let real = cut / (turn / 2.0).tan();
                let handle = 4.0 / 3.0 * (turn / 4.0).tan() * real;
                Some([
                    [0, 1].map(|k| v[k] - u[k] * cut),
                    [0, 1].map(|k| v[k] - u[k] * (cut - handle)),
                    [0, 1].map(|k| v[k] + w[k] * (cut - handle)),
                    [0, 1].map(|k| v[k] + w[k] * cut),
                ])
            };
            let corners: Vec<_> = (0..n).map(corner).collect();
            let mut segs = Vec::new();
            for (seg, cut) in contour.segs.iter().zip(&corners) {
                match cut {
                    Some([before, a, b, after]) => {
                        segs.push(Seg::Line(*before));
                        segs.push(Seg::Cubic(*a, *b, *after));
                    }
                    None => segs.push(*seg),
                }
            }
            if contour.closed
                && let Some(Some([_, _, _, after])) = corners.last()
            {
                contour.start = *after;
            }
            contour.segs = segs;
        }
    }

    pub fn flatten(&self, tolerance: f64) -> Vec<Run> {
        self.0
            .iter()
            .map(|contour| {
                let mut points = vec![contour.start];
                let mut push = |p: P| {
                    if distance(points[points.len() - 1], p) > 1e-9 {
                        points.push(p);
                    }
                    p
                };
                let mut at = contour.start;
                for seg in &contour.segs {
                    match *seg {
                        Seg::Line(p) => at = push(p),
                        Seg::Cubic(a, b, p) => {
                            let bend = |x: P, y: P, z: P| {
                                (x[0] - 2.0 * y[0] + z[0]).hypot(x[1] - 2.0 * y[1] + z[1])
                            };
                            let most = bend(at, a, b).max(bend(a, b, p));
                            let n = (0.75 * most / tolerance).sqrt().ceil().clamp(1.0, 128.0);
                            for i in 1..=n as u32 {
                                let t = f64::from(i) / n;
                                let s = 1.0 - t;
                                push([0, 1].map(|k| {
                                    s * s * s * at[k]
                                        + 3.0 * s * s * t * a[k]
                                        + 3.0 * s * t * t * b[k]
                                        + t * t * t * p[k]
                                }));
                            }
                            at = p;
                        }
                    }
                }
                if contour.closed
                    && points.len() > 2
                    && distance(points[0], points[points.len() - 1]) < 1e-9
                {
                    points.pop();
                }
                Run {
                    points,
                    closed: contour.closed,
                }
            })
            .collect()
    }
}

pub fn distance(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Shortens a line from its end by `by`, and says which way it then points.
pub fn trim_end(points: &mut Vec<P>, by: f64) {
    let mut left = by;
    while points.len() > 1 {
        let (a, b) = (points[points.len() - 2], points[points.len() - 1]);
        let length = distance(a, b);
        if length > left {
            let t = left / length;
            let last = points.len() - 1;
            points[last] = [0, 1].map(|k| b[k] + (a[k] - b[k]) * t);
            return;
        }
        left -= length;
        points.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(points: &[P]) -> f64 {
        (0..points.len())
            .map(|i| {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                (a[0] * b[1] - b[0] * a[1]) / 2.0
            })
            .sum::<f64>()
            .abs()
    }

    fn square() -> Outline {
        Outline::default().poly(&[[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]])
    }

    #[test]
    fn corners_round_off_and_never_cross() {
        let mut rounded = square();
        rounded.round(20.0);
        let run = &rounded.flatten(0.01)[0];
        let wanted = 10_000.0 - (4.0 - std::f64::consts::PI) * 400.0;
        assert!((area(&run.points) - wanted).abs() < 1.5);
        let mut full = square();
        full.round(1000.0);
        let circle = std::f64::consts::PI * 2500.0;
        assert!((area(&full.flatten(0.01)[0].points) - circle).abs() < 5.0);
    }

    #[test]
    fn arcs_are_round_and_paths_are_read() {
        let circle = Outline::default().ellipse([0.0, 0.0], [50.0, 50.0]);
        for p in &circle.flatten(0.05)[0].points {
            assert!((p[0].hypot(p[1]) - 50.0).abs() < 0.06);
        }
        let path = Outline::svg("M0 0H8V6H100L80 33L100 60H8V100H0Z");
        assert!(path.0[0].closed && path.0[0].segs.len() == 8);
        let fitted = path.fit(50.0, 20.0).flatten(0.1);
        let bounds = crate::object::frame::around(fitted[0].points.clone()).unwrap();
        assert_eq!(bounds, [0.0, 0.0, 50.0, 20.0]);
    }

    #[test]
    fn a_line_is_trimmed_across_its_points() {
        let mut line = vec![[0.0, 0.0], [10.0, 0.0], [12.0, 0.0]];
        trim_end(&mut line, 5.0);
        assert_eq!(line, [[0.0, 0.0], [7.0, 0.0]]);
    }
}
