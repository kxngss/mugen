//! Words as letters with a place each, and the shapes of the letters.

use super::{Area, Group, Item, Matrix, Mix, P, Paint, Path, Pen, Photo, Ramp, Step, Tone};
use crate::object::image::Picture;
use rune_font::{Brush, ColorPainter, ColorStop, CompositeMode, F2Dot14, FontRef, GlyphId};
use std::sync::Arc;

/// One face of a font as it is used: with its weight and slant.
pub struct Font {
    /// The file it comes from, and a number to know it by.
    pub data: Arc<dyn AsRef<[u8]> + Send + Sync>,
    pub id: u64,
    pub index: u32,
    /// Where on the font's axes it is.
    pub coords: Vec<i16>,
    /// Whether the letters are thickened or slanted, as the font has no such face.
    pub bold: bool,
    pub slant: bool,
    /// Units in the height of a letter.
    pub units: f64,
}

/// How far a slanted letter leans: the tangent of 12 degrees.
const LEAN: f64 = 0.212_556_6;

impl PartialEq for Font {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.index == other.index
            && self.coords == other.coords
            && (self.bold, self.slant) == (other.bold, other.slant)
    }
}

impl Font {
    pub fn face(&self) -> Option<FontRef<'_>> {
        FontRef::from_index((*self.data).as_ref(), self.index).ok()
    }

    fn spots(&self) -> Vec<F2Dot14> {
        self.coords.iter().map(|v| F2Dot14(*v)).collect()
    }

    /// A letter's outline, upwards from the line it stands on, in units of its size.
    pub fn outline(&self, glyph: u16) -> Path {
        let mut path = self.straight(glyph);
        if self.slant {
            path = path.map(|[x, y]| [x + y * LEAN, y]);
        }
        path
    }

    fn straight(&self, glyph: u16) -> Path {
        let mut sink = Sink::default();
        let Some(face) = self.face() else {
            return sink.path;
        };
        let by = 1.0 / self.units;
        let mut scratch = Default::default();
        // What it gives before an error is still the most of the letter there is.
        let _ = face.outline_glyph(GlyphId(glyph), &self.spots(), &mut scratch, &mut sink);
        sink.path.map(|p| p.map(|v| v * by))
    }

    /// How much line thickens a letter of a font that has no bold, in units of its size.
    pub fn weight(&self, size: f64) -> f64 {
        if !self.bold {
            return 0.0;
        }
        let t = ((size - 9.0) / 27.0).clamp(0.0, 1.0);
        1.0 / 24.0 + t * (1.0 / 32.0 - 1.0 / 24.0)
    }

    /// How far a letter moves the next one, in units of its size.
    pub fn advance(&self, glyph: u16) -> f64 {
        let wide = self
            .face()
            .and_then(|face| face.advance_width(GlyphId(glyph), None, &self.spots()));
        wide.map_or(0.0, |wide| f64::from(wide) / self.units)
    }

    /// A letter with colours of its own, such as an emoji, in units of its size and upwards.
    pub fn colored(&self, glyph: u16, ink: Tone) -> Option<Item> {
        let face = self.face()?;
        let mut paint = Colors {
            font: self,
            ink,
            palette: face.cpal().ok().flatten(),
            stack: vec![Group::of(Vec::new())],
            places: vec![Matrix::scaled([1.0 / self.units; 2])],
        };
        let spots = self.spots();
        let painted = rune_font::Colr::paint_glyph(&face, GlyphId(glyph), &spots, &mut paint);
        if painted == Ok(true) {
            while paint.stack.len() > 1 {
                paint.close();
            }
            let group = paint.stack.pop()?;
            return (!group.items.is_empty()).then(|| Item::Group(Box::new(group)));
        }
        for kind in [rune_font::BitmapFormat::Sbix, rune_font::BitmapFormat::Cbdt] {
            let Some(found) = rune_font::select_bitmap_glyph(&face, kind, None, GlyphId(glyph))
            else {
                continue;
            };
            let rune_font::BitmapData::Png(bytes) = found.data else {
                continue;
            };
            let picture = crate::formats::object_builders::Pictures::new().decode(bytes.to_vec())?;
            let size = picture.image.size()?.map(f64::from);
            let ppem = [found.ppem_x, found.ppem_y].map(|v| f64::from(v).max(1.0));
            let x = f64::from(found.bearing_x) / self.units
                + f64::from(found.inner_bearing_x) / ppem[0];
            let y = f64::from(found.bearing_y) / self.units
                + f64::from(found.inner_bearing_y) / ppem[1];
            let [w, h] = [size[0] / ppem[0], size[1] / ppem[1]];
            let top = match found.placement_origin {
                rune_font::BitmapOrigin::TopLeft => y,
                rune_font::BitmapOrigin::BottomLeft => y + h,
            };
            return Some(Item::Photo(
                Photo::plain(picture),
                Matrix([w, 0.0, 0.0, -h, x, top]),
            ));
        }
        None
    }
}

impl Photo {
    pub fn plain(picture: Arc<Picture>) -> Self {
        Self {
            picture,
            crop: [0.0; 4],
            adjust: [0.0; 4],
            invert: false,
            hard: false,
        }
    }
}

/// Takes down an outline as a font draws it.
#[derive(Default)]
pub struct Sink {
    pub path: Path,
    at: P,
}

impl rune_font::OutlineSink for Sink {
    fn move_to(&mut self, x: f32, y: f32) {
        self.at = [x, y].map(f64::from);
        self.path.0.push(Step::Move(self.at));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.at = [x, y].map(f64::from);
        self.path.0.push(Step::Line(self.at));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (c, to) = ([cx, cy].map(f64::from), [x, y].map(f64::from));
        let near = |p: P| [0, 1].map(|i| p[i] + (c[i] - p[i]) * 2.0 / 3.0);
        self.path.0.push(Step::Curve(near(self.at), near(to), to));
        self.at = to;
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.at = [x, y].map(f64::from);
        let [a, b] = [[ax, ay], [bx, by]].map(|p| p.map(f64::from));
        self.path.0.push(Step::Curve(a, b, self.at));
    }

    fn close(&mut self) {
        self.path.0.push(Step::Close);
    }
}

/// Takes down how a font paints a letter in colour.
struct Colors<'a> {
    font: &'a Font,
    ink: Tone,
    palette: Option<rune_font::Cpal<'a>>,
    stack: Vec<Group>,
    places: Vec<Matrix>,
}

impl Colors<'_> {
    fn place(&self) -> Matrix {
        self.places.last().copied().unwrap_or(Matrix::SAME)
    }

    fn open(&mut self, clip: Option<Path>, mix: Mix) {
        self.stack.push(Group {
            clip: clip
                .map(|path| Area { path, even: false })
                .into_iter()
                .collect(),
            mix,
            ..Group::of(Vec::new())
        });
    }

    fn close(&mut self) {
        if self.stack.len() > 1
            && let Some(group) = self.stack.pop()
        {
            self.put(Item::Group(Box::new(group)));
        }
    }

    fn put(&mut self, item: Item) {
        if let Some(group) = self.stack.last_mut() {
            group.items.push(item);
        }
    }

    fn tone(&self, index: u16, alpha: f32) -> Tone {
        let own = (index != u16::MAX)
            .then(|| self.palette.as_ref()?.color(0, index))
            .flatten();
        let tone = own.map_or(self.ink, |c| Tone {
            rgb: u32::from_be_bytes([0, c.r, c.g, c.b]),
            alpha: f64::from(c.a) / 255.0,
        });
        Tone {
            alpha: tone.alpha * f64::from(alpha),
            ..tone
        }
    }

    fn paint(&self, brush: Brush<'_>, place: Matrix) -> Paint {
        let stops = |stops: &[ColorStop]| -> Vec<(f64, Tone)> {
            let tone = |s: &ColorStop| {
                (
                    f64::from(s.stop_offset),
                    self.tone(s.palette_index, s.alpha),
                )
            };
            stops.iter().map(tone).collect()
        };
        let ramp = |from: P, to: P, radii, stops: Vec<(f64, Tone)>| match stops.len() {
            0 => Paint::Plain(self.ink),
            1 => Paint::Plain(stops[0].1),
            _ => Paint::Ramp(Arc::new(Ramp {
                from,
                to,
                radii,
                place,
                stops,
                on: [true; 2],
            })),
        };
        let point = |p: rune_font::Point2D| [p.x, p.y].map(f64::from);
        match brush {
            Brush::Solid {
                palette_index,
                alpha,
            } => Paint::Plain(self.tone(palette_index, alpha)),
            Brush::LinearGradient {
                p0,
                p1,
                color_stops,
                ..
            } => ramp(point(p0), point(p1), None, stops(color_stops)),
            Brush::RadialGradient {
                c0,
                r0,
                c1,
                r1,
                color_stops,
                ..
            } => ramp(
                point(c0),
                point(c1),
                Some([r0, r1].map(f64::from)),
                stops(color_stops),
            ),
            // shortcut: colours around a point become the one in their middle, draw wedges if a
            // font for emoji turns up that uses them for more than shading.
            Brush::SweepGradient { color_stops, .. } => {
                let stops = stops(color_stops);
                Paint::Plain(stops.get(stops.len() / 2).map_or(self.ink, |s| s.1))
            }
        }
    }
}

impl ColorPainter for Colors<'_> {
    fn push_transform(&mut self, by: rune_font::Affine2D) {
        let place = self.place().after(&affine(by));
        self.places.push(place);
    }

    fn pop_transform(&mut self) {
        self.places.pop();
    }

    fn push_clip_glyph(&mut self, glyph: GlyphId) {
        let path = self.shape(glyph);
        self.open(Some(path), Mix::Normal);
    }

    fn push_clip_box(&mut self, clip: rune_font::ClipBox) {
        let rect = [clip.x_min, clip.y_min, clip.x_max, clip.y_max].map(f64::from);
        let path = Path::rect(rect).placed(&self.place());
        self.open(Some(path), Mix::Normal);
    }

    fn pop_clip(&mut self) {
        self.close();
    }

    fn fill(&mut self, brush: Brush<'_>) {
        let paint = self.paint(brush, self.place());
        // The clip says where. Nothing of a letter is farther out than this.
        let all = Path::rect([-8.0, -8.0, 8.0, 8.0]);
        self.put(Item::fill(all, paint));
    }

    fn fill_glyph(&mut self, glyph: GlyphId, by: Option<rune_font::Affine2D>, brush: Brush<'_>) {
        let place = by.map_or(self.place(), |by| self.place().after(&affine(by)));
        let paint = self.paint(brush, place);
        let path = self.shape(glyph);
        self.put(Item::fill(path, paint));
    }

    fn push_layer(&mut self, mode: CompositeMode) {
        self.open(
            None,
            match mode {
                CompositeMode::Multiply => Mix::Multiply,
                CompositeMode::Screen => Mix::Screen,
                CompositeMode::Overlay => Mix::Overlay,
                CompositeMode::Darken => Mix::Darken,
                CompositeMode::Lighten => Mix::Lighten,
                CompositeMode::ColorDodge => Mix::Dodge,
                CompositeMode::ColorBurn => Mix::Burn,
                CompositeMode::HardLight => Mix::HardLight,
                CompositeMode::SoftLight => Mix::SoftLight,
                CompositeMode::Difference => Mix::Difference,
                CompositeMode::Exclusion => Mix::Exclusion,
                CompositeMode::Plus => Mix::Add,
                _ => Mix::Normal,
            },
        );
    }

    fn pop_layer(&mut self) {
        self.close();
    }
}

impl Colors<'_> {
    fn shape(&self, glyph: GlyphId) -> Path {
        // Outlines come in units of the size already.
        let to = self.place().after(&Matrix::scaled([self.font.units; 2]));
        self.font.straight(glyph.0).placed(&to)
    }
}

fn affine(by: rune_font::Affine2D) -> Matrix {
    Matrix([by.xx, by.yx, by.xy, by.yy, by.dx, by.dy].map(f64::from))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub id: u16,
    pub at: P,
    /// What it stands for. Of several glyphs for the same letters, only the first says so.
    pub text: String,
}

/// Letters of one font, size and colour in a row.
pub struct Run {
    pub font: Arc<Font>,
    pub size: f64,
    /// From where the letters are, downwards, to the board.
    pub place: Matrix,
    pub glyphs: Vec<Glyph>,
    pub paint: Paint,
    /// Drawn behind the letters, this far out.
    pub outline: Option<(f64, Paint)>,
    /// Only there to be found and copied: something else paints them.
    pub hidden: bool,
}

impl Run {
    /// From a letter's own units to the board.
    pub fn stand(&self, glyph: &Glyph) -> Matrix {
        let [x, y] = glyph.at;
        self.place
            .after(&Matrix([self.size, 0.0, 0.0, -self.size, x, y]))
    }

    pub fn bounds(&self) -> Option<[f64; 4]> {
        let by = self.size * 1.3 + self.outline.as_ref().map_or(0.0, |o| o.0);
        let points = self.glyphs.iter().flat_map(|glyph| {
            let [x, y] = glyph.at;
            Path::rect([x - by, y - by, x + by, y + by])
                .placed(&self.place)
                .0
        });
        let points: Vec<Step> = points.collect();
        Path(points).bounds()
    }

    /// The letters as plain shapes, for where there are no fonts.
    pub fn shapes(&self) -> Vec<Item> {
        if self.hidden {
            return Vec::new();
        }
        let mut path = Path::default();
        for glyph in &self.glyphs {
            let to = self.stand(glyph);
            path.0.extend(self.font.outline(glyph.id).placed(&to).0);
        }
        if path.0.is_empty() {
            return Vec::new();
        }
        let scale = self.place.scale();
        let mut all = Vec::new();
        let heavy = self.font.weight(self.size) * self.size;
        let pen = |width: f64| Pen::round((width * scale).max(1e-6));
        if let Some((width, paint)) = &self.outline {
            all.push(Item::Line(
                path.clone(),
                pen(heavy + 2.0 * width),
                paint.clone(),
            ));
        }
        if heavy > 0.0 {
            all.push(Item::Line(path.clone(), pen(heavy), self.paint.clone()));
        }
        all.push(Item::fill(path, self.paint.clone()));
        all
    }
}
