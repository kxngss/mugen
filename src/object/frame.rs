//! Where an object lies: its frame in the world, boxes, and the view it is drawn through.

/// Where an object lies in the world. `angle` is clockwise, in radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub center: [f64; 2],
    pub size: [f64; 2],
    pub angle: f64,
    pub flip: [bool; 2],
}

impl Frame {
    /// The upright frame around left, top, right, bottom.
    pub fn around([l, t, r, b]: [f64; 4]) -> Self {
        Self {
            center: [(l + r) / 2.0, (t + b) / 2.0],
            size: [r - l, b - t],
            angle: 0.0,
            flip: [false; 2],
        }
    }

    /// A point given from the centre, before mirroring and turning, in the world.
    pub fn to_world(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let sign = self.flip.map(|f| if f { -1.0 } else { 1.0 });
        let (sin, cos) = self.angle.sin_cos();
        let (x, y) = (x * sign[0], y * sign[1]);
        [
            self.center[0] + x * cos - y * sin,
            self.center[1] + x * sin + y * cos,
        ]
    }

    pub fn to_local(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let (sin, cos) = self.angle.sin_cos();
        let (x, y) = (x - self.center[0], y - self.center[1]);
        let sign = self.flip.map(|f| if f { -1.0 } else { 1.0 });
        [(x * cos + y * sin) * sign[0], (y * cos - x * sin) * sign[1]]
    }

    /// Where a point that belongs to a thing framed by `home` lies once it is framed by `self`.
    pub fn carry(&self, home: &Self, [x, y, r]: [f64; 3]) -> [f64; 3] {
        if self == home {
            return [x, y, r];
        }
        let by = self.scale_from(home);
        let [lx, ly] = home.to_local([x, y]);
        let [wx, wy] = self.to_world([lx * by[0], ly * by[1]]);
        [wx, wy, r * (by[0] * by[1]).sqrt()]
    }

    pub(super) fn scale_from(&self, home: &Self) -> [f64; 2] {
        [0, 1].map(|i| {
            if home.size[i] > 1e-6 {
                (self.size[i] / home.size[i]).max(1e-6)
            } else {
                1.0
            }
        })
    }

    /// The four corners in the world, clockwise from the top left before turning.
    pub fn corners(&self) -> [[f64; 2]; 4] {
        let [w, h] = self.size.map(|v| v / 2.0);
        [[-w, -h], [w, -h], [w, h], [-w, h]].map(|p| self.to_world(p))
    }

    /// The upright world box around the frame, grown by `by` before turning.
    pub fn bounds(&self, by: f64) -> [f64; 4] {
        let grown = Self {
            size: self.size.map(|v| v + 2.0 * by),
            ..*self
        };
        around(grown.corners()).unwrap_or_default()
    }

    pub fn contains(&self, at: [f64; 2], slack: f64) -> bool {
        let p = self.to_local(at);
        (0..2).all(|i| p[i].abs() <= self.size[i] / 2.0 + slack)
    }
}

/// The box around points: left, top, right, bottom.
pub fn around(points: impl IntoIterator<Item = [f64; 2]>) -> Option<[f64; 4]> {
    points.into_iter().map(|[x, y]| [x, y, x, y]).reduce(join)
}

pub fn join([l, t, r, b]: [f64; 4], [x, y, u, v]: [f64; 4]) -> [f64; 4] {
    [l.min(x), t.min(y), r.max(u), b.max(v)]
}

pub fn overlap(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

/// Whether a point is in a box or within `slack` of it.
pub fn close([l, t, r, b]: [f64; 4], [x, y]: [f64; 2], slack: f64) -> bool {
    !(x < l - slack || y < t - slack || x > r + slack || y > b + slack)
}

/// The camera a layer is drawn through, and the layer's size.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub origin: [f64; 2],
    pub zoom: f64,
    pub size: [f64; 2],
}

impl View {
    pub fn point(&self, [x, y]: [f64; 2]) -> [f32; 2] {
        [
            (self.origin[0] + x * self.zoom) as f32,
            (self.origin[1] + y * self.zoom) as f32,
        ]
    }

    /// A world box on screen.
    pub fn rect(&self, [l, t, r, b]: [f64; 4]) -> [f64; 4] {
        let at = |i: usize, v: f64| self.origin[i] + v * self.zoom;
        [at(0, l), at(1, t), at(0, r), at(1, b)]
    }

    pub fn shows(&self, bounds: [f64; 4]) -> bool {
        overlap(self.rect(bounds), [0.0, 0.0, self.size[0], self.size[1]])
    }
}
