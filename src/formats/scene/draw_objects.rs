//! Objects as drawing steps, with the measures the board paints them with.

use super::letters::{Font, Glyph, Run};
use super::{
    Area, Corner, End, Group, Item, Matrix, Mix, P, Paint, Path, Pen, Photo, Ramp, Soft, Step, Tone,
};
use crate::object::blend::Blend;
use crate::object::data::{self, Drawing, Mark};
use crate::object::frame::Frame;
use crate::object::image::ImageBody;
use crate::object::ink::Stroke;
use crate::object::math::MathBody;
use crate::object::shape::{Cap, Dash, Fill, Join, Pattern, Ramp as Way, ShapeBody};
use crate::object::text::parts::Parts;
use crate::object::text::{self, Overflow, Sizing, TextBody};
use crate::object::{Body, Object};
use rune::Color;
use rune::text::{Alignment, BreakReason, BrokenParagraph, RichLayoutOptions, TextSystem};
use std::sync::Arc;

/// How much finer than a point curves are worked out.
const FINE: f64 = 4.0;

pub fn mix(blend: Blend) -> Mix {
    match blend {
        Blend::Normal => Mix::Normal,
        Blend::Multiply => Mix::Multiply,
        Blend::Screen => Mix::Screen,
        Blend::Add => Mix::Add,
        Blend::Lighten => Mix::Lighten,
        Blend::Darken => Mix::Darken,
        Blend::HardLight => Mix::HardLight,
    }
}

/// Turns objects into drawing steps. One belongs to one thread.
pub struct Painter {
    letters: TextSystem,
    fonts: Vec<Arc<Font>>,
}

/// What a box looks like behind and around what is in it.
struct Boxed {
    rect: [f64; 4],
    radius: f64,
    fill: Option<Color>,
    border: Option<(f64, Color)>,
}

impl Boxed {
    fn back(&self, place: &Matrix) -> Option<Item> {
        let path = Path::rounded(self.rect, [self.radius; 4]).placed(place);
        self.fill.map(|color| Item::fill(path, color))
    }

    /// The border, which lies inside the box.
    fn front(&self, place: &Matrix) -> Option<Item> {
        let (width, color) = self.border?;
        let [l, t, r, b] = self.rect;
        let half = (width / 2.0).min((r - l) / 2.0).min((b - t) / 2.0);
        let rect = [l + half, t + half, r - half, b - half];
        let path = Path::rounded(rect, [(self.radius - half).max(0.0); 4]).placed(place);
        let pen = Pen {
            corner: Corner::Sharp,
            ..Pen::flat(width)
        };
        Some(Item::Line(path, pen, color.into()))
    }
}

impl Painter {
    pub fn new() -> Self {
        Self {
            letters: TextSystem::for_child_surface(),
            fonts: Vec::new(),
        }
    }

    /// An object as it shows, or nothing if all of it is gone. `ink` stands in for automatic
    /// colours.
    pub fn object(&mut self, object: &Object, ink: Color) -> Option<Item> {
        let frame = &object.frame;
        let (items, opacity) = match &object.body {
            Body::Ink { stroke, .. } => {
                let look = &stroke.look;
                let color = look.color.map_or(ink, Color::srgb);
                let stroke = object.stroke()?;
                (inked(&stroke, color, object.id), look.opacity)
            }
            Body::Text(body) => (self.text(body, frame, ink), body.look.opacity),
            Body::Shape(body) => (self.shape(body, frame, ink), body.look.opacity),
            Body::Image(body) => (picture(body, frame, ink), body.look.opacity),
            Body::Data(body) => {
                let head = if body.is_table() { body.head() } else { 0.0 };
                let drawing = body.draw(frame.size, ink);
                let items = self.data(&body.look, &drawing, head, frame, ink);
                (items, body.look.opacity)
            }
            Body::Math(body) => (formula(body, frame, ink), body.look.opacity),
            Body::Graph(body) => {
                let look = &body.look.chart;
                let (drawing, head) = body.finished(frame.size, ink);
                (self.data(look, &drawing, head, frame, ink), look.opacity)
            }
            Body::Audio(body) => {
                let drawing = body.still(frame.size, ink);
                let items = self.data(&body.chart(), &drawing, 0.0, frame, ink);
                (items, body.look.opacity)
            }
        };
        let holes = object.cuts.iter().flat_map(|cut| {
            let path = cut.path.mapped(|p| frame.carry(&cut.home, p));
            let alpha = (cut.path.look.opacity / 100.0) as f32;
            inked(&path, Color::BLACK.alpha(alpha), object.id)
        });
        let mut group = Group {
            alpha: opacity / 100.0,
            mix: mix(object.blend()),
            holes: holes.collect(),
            ..Group::of(items)
        };
        let plain = group.alpha >= 1.0 && group.mix == Mix::Normal && group.holes.is_empty();
        if plain && group.items.len() == 1 {
            return group.items.pop();
        }
        (!group.items.is_empty()).then(|| Item::Group(Box::new(group)))
    }

    fn shape(&mut self, body: &ShapeBody, frame: &Frame, ink: Color) -> Vec<Item> {
        let look = &body.look;
        let place = Matrix::of(frame);
        let outline = body.outline(frame.size);
        let mut all = Vec::new();
        let area = Area {
            path: Path::of(&outline, true).placed(&place),
            even: true,
        };
        if body.entry.fills() && !area.path.0.is_empty() {
            let solid = |color: Option<u32>| -> Paint {
                let alpha = (look.fill_opacity / 100.0) as f32;
                color.map_or(ink, Color::srgb).alpha(alpha).into()
            };
            match look.fill {
                Fill::None => {}
                Fill::Solid => all.push(Item::Fill(area, solid(look.color))),
                Fill::Gradient => {
                    let paint = Paint::Ramp(Arc::new(gradient(body, frame, ink)));
                    all.push(Item::Fill(area, paint));
                }
                Fill::Pattern => {
                    if look.pattern_back {
                        all.push(Item::Fill(area.clone(), solid(look.color)));
                    }
                    all.push(Group::clipped(pattern(body, frame, ink), area));
                }
            }
        }
        if body.stroked() && look.width > 0.0 {
            let color = look
                .stroke_color
                .map_or(ink, Color::srgb)
                .alpha((look.stroke_opacity / 100.0) as f32);
            all.extend(lines(body, frame, color.into()));
        }
        if !body.words.is_empty() {
            let inside = body.text_frame(frame);
            let ink = body.text_ink(ink);
            let place = corner(&inside);
            all.extend(self.words(
                &look.text,
                &body.words,
                &body.parts,
                inside.size,
                &place,
                ink,
            ));
        }
        if look.shadow {
            let color = look
                .shadow_color
                .map_or(ink, Color::srgb)
                .alpha((look.shadow_opacity / 100.0) as f32);
            shade(
                &mut all,
                [look.shadow_x, look.shadow_y],
                look.shadow_blur,
                color,
            );
        }
        all
    }

    fn text(&mut self, body: &TextBody, frame: &Frame, ink: Color) -> Vec<Item> {
        let look = &body.look;
        let place = corner(frame);
        let boxed = Boxed {
            rect: [0.0, 0.0, frame.size[0], frame.size[1]],
            radius: look.radius,
            fill: look.fill.then(|| {
                let alpha = (look.fill_opacity / 100.0) as f32;
                look.fill_color.map_or(ink, Color::srgb).alpha(alpha)
            }),
            border: (look.border > 0.0)
                .then(|| (look.border, look.border_color.map_or(ink, Color::srgb))),
        };
        let parts = body.shown(&body.words, &body.parts, ink);
        let own = body.word_ink(ink);
        let words = self.words(look, &body.words, &parts, frame.size, &place, own);
        // A box casts the shadow. Without one, the letters do.
        let mut back: Vec<Item> = boxed.back(&place).into_iter().collect();
        let mut words = words;
        if look.shadow {
            let color = look
                .shadow_color
                .map_or(ink, Color::srgb)
                .alpha((look.shadow_opacity / 100.0) as f32);
            let caster = if look.fill { &mut back } else { &mut words };
            shade(
                caster,
                [look.shadow_x, look.shadow_y],
                look.shadow_blur,
                color,
            );
        }
        back.extend(boxed.front(&place));
        back.extend(words);
        back
    }

    /// A drawing in its box, which begins `top` under the top of the frame.
    fn data(
        &mut self,
        look: &data::Look,
        drawing: &Drawing,
        top: f64,
        frame: &Frame,
        ink: Color,
    ) -> Vec<Item> {
        let place = corner(frame);
        let [w, h] = frame.size;
        let boxed = Boxed {
            rect: [0.0, top, w, h.max(top)],
            radius: look.radius,
            fill: (look.fill_opacity > 0.0).then(|| {
                let alpha = (look.fill_opacity / 100.0) as f32;
                look.fill.map_or(ink, Color::srgb).alpha(alpha)
            }),
            border: (look.border > 0.0).then(|| {
                (
                    look.border,
                    look.border_color.map_or(look.ink(ink), Color::srgb),
                )
            }),
        };
        let shadow = Color::BLACK.alpha((look.shadow_opacity / 100.0) as f32);
        let mut back: Vec<Item> = boxed.back(&place).into_iter().collect();
        let backed = !back.is_empty();
        if look.shadow && backed {
            shade(&mut back, [0.0, look.shadow_y], look.shadow_blur, shadow);
        }
        let regions = drawing.regions.iter().map(|(region, color)| {
            let mut path = Path::default();
            region.iter().for_each(|line| path.push(line.iter().copied(), true));
            let area = Area {
                path: path.placed(&place),
                even: true,
            };
            Item::Fill(area, (*color).into())
        });
        let mut marks: Vec<Item> = regions.collect();
        marks.extend(drawing.marks.iter().map(|m| mark(m, &place)));
        for sign in &drawing.signs {
            let to = place.after(&sign.place());
            let parts = sign.set.parts.iter();
            let letters = parts.map(|(own, path)| Item::fill(path.placed(&to), own.unwrap_or(sign.ink)));
            marks.extend(letters);
        }
        if look.radius > 0.0 && !marks.is_empty() {
            let path = Path::rounded(boxed.rect, [look.radius; 4]).placed(&place);
            back.push(Group::clipped(marks, Area { path, even: false }));
        } else {
            back.extend(marks);
        }
        for words in &drawing.words {
            let [x, y, w, h] = words.rect;
            let place = place.after(&Matrix::moved([x, y]));
            let none = Parts::default();
            back.extend(self.words(&words.look, &words.words, &none, [w, h], &place, words.ink));
        }
        back.extend(boxed.front(&place));
        if look.shadow && !backed {
            shade(&mut back, [0.0, look.shadow_y], look.shadow_blur, shadow);
        }
        back
    }

    /// Words in a box of `size` whose top left corner is where `place` begins.
    pub fn words(
        &mut self,
        look: &text::Look,
        words: &str,
        parts: &Parts,
        size: [f64; 2],
        place: &Matrix,
        ink: Color,
    ) -> Vec<Item> {
        let color = look.color.map_or(ink, Color::srgb);
        let outline = (look.outline > 0.0).then(|| {
            let color = look.outline_color.map_or(ink, Color::srgb);
            (look.outline.min(16.0), Paint::from(color))
        });
        let (fitted, blocks) = look.blocks(words, parts, size);
        let style = fitted.style(1.0);
        let mut all = Vec::new();
        for block in blocks {
            if let Some(mark) = &block.mark {
                let laid = self
                    .letters
                    .layout_rich_with(mark, &[], style, 1.0, None, options(0));
                let at = [block.left, block.top];
                self.runs(&laid, mark, 1, at, place, &outline, &|_| color, &mut all);
            }
            let limit = look.wraps().then(|| block.room.max(1.0) as f32);
            let align = look.align as usize;
            let mut said = block.words.clone();
            let mut laid = self.letters.layout_rich_with(
                &said,
                &block.spans,
                style,
                1.0,
                limit,
                options(align),
            );
            if laid.lines().len() > block.most {
                let last = |i: usize| laid.lines().nth(i).map_or(0..0, |line| line.text_range());
                // Some of the word that went to the next line may still have room.
                let range = last(block.most - 1).start..last(block.most).end;
                // The last line that shows ends in dots, after as many words as leave room.
                let mut end = said[..range.end].trim_end().len();
                loop {
                    let short = format!("{}…", &said[..end]);
                    let tried = self.letters.layout_rich_with(
                        &short,
                        &block.spans,
                        style,
                        1.0,
                        limit,
                        options(align),
                    );
                    let last = said[range.start..end].char_indices().next_back();
                    if tried.lines().len() <= block.most || last.is_none() {
                        (said, laid) = (short, tried);
                        break;
                    }
                    end = range.start + last.map_or(0, |(at, _)| at);
                }
            }
            // Without a width to break at, a line is moved into place here.
            let free = if look.wraps() {
                0.0
            } else {
                (block.room - f64::from(laid.width)) * [0.0, 0.5, 1.0][align]
            };
            let at = [block.left + block.hang + free, block.top];
            let tone = |byte: usize| {
                let own = block.spans.iter().rfind(|s| {
                    s.color.is_some() && (s.start as usize..s.end as usize).contains(&byte)
                });
                own.and_then(|s| s.color).unwrap_or(color)
            };
            for span in block.spans.iter().filter(|s| s.bg.is_some()) {
                let range = span.start as usize..span.end as usize;
                let back = span.bg.unwrap_or(Color::TRANSPARENT);
                for (rect, _) in stretches(&laid, &said, &range, at).take(block.most) {
                    all.push(Item::fill(Path::rect(rect).placed(place), back));
                }
            }
            self.runs(
                &laid, &said, block.most, at, place, &outline, &tone, &mut all,
            );
            let whole = 0..said.len();
            let (mut under, mut struck): (Vec<_>, Vec<_>) = block
                .strokes
                .iter()
                .map(|stroke| stroke.range())
                .partition(|range| {
                    let line = rune::text::TextDecoration::underline(range.clone());
                    block.strokes.contains(&line)
                });
            if look.underline {
                under.push(whole.clone());
            }
            if look.strike {
                struck.push(whole);
            }
            for (ranges, through) in [(under, false), (struck, true)] {
                for range in ranges {
                    for (rect, line) in stretches(&laid, &said, &range, at).take(block.most) {
                        let [offset, tall] = line[usize::from(through)];
                        let top = line[2][0] - offset;
                        // As Rune does, not under the space a line was broken at.
                        let [left, right] = if through { [rect[0], rect[2]] } else { line[3] };
                        if left >= right {
                            continue;
                        }
                        let rect = [left, top, right, top + tall];
                        all.push(Item::fill(
                            Path::rect(rect).placed(place),
                            tone(range.start),
                        ));
                    }
                }
            }
        }
        let clips = look.sizing == Sizing::Fixed
            && matches!(look.overflow, Overflow::Clip | Overflow::Ellipsis);
        if clips && !all.is_empty() {
            let path = Path::rect([0.0, 0.0, size[0], size[1]]).placed(place);
            return vec![Group::clipped(all, Area { path, even: false })];
        }
        all
    }

    #[allow(clippy::too_many_arguments)]
    fn runs(
        &mut self,
        laid: &BrokenParagraph,
        words: &str,
        most: usize,
        at: P,
        place: &Matrix,
        outline: &Option<(f64, Paint)>,
        tone: &dyn Fn(usize) -> Color,
        all: &mut Vec<Item>,
    ) {
        for line in laid.lines().take(most) {
            for run in line.glyph_runs() {
                let face = run.face();
                let (data, id) = face.blob.clone().into_raw_parts();
                let font = self.font(Font {
                    data,
                    id,
                    index: face.index,
                    coords: run.normalized_coords().to_vec(),
                    bold: run.synth_bold(),
                    slant: face.synthesis.skew().is_some(),
                    units: 1000.0,
                });
                let size = f64::from(run.font_size());
                let mut placed = run.positioned_glyphs();
                // Letters of one colour in a row, or one that brings its own picture.
                let mut pieces: Vec<(Color, Vec<Glyph>, Option<Item>)> = Vec::new();
                for cluster in run.visual_clusters() {
                    let range = cluster.text_range();
                    let color = tone(range.start);
                    let mut text = words.get(range).unwrap_or_default();
                    for _ in cluster.glyphs() {
                        let Some(glyph) = placed.next() else { break };
                        let [x, y] = [glyph.x, glyph.y].map(f64::from);
                        let glyph = Glyph {
                            id: glyph.id as u16,
                            at: [at[0] + x, at[1] + y],
                            text: std::mem::take(&mut text).to_owned(),
                        };
                        let own = font.colored(glyph.id, color.into());
                        match pieces.last_mut() {
                            Some((same, glyphs, None)) if own.is_none() && *same == color => {
                                glyphs.push(glyph);
                            }
                            _ => pieces.push((color, vec![glyph], own)),
                        }
                    }
                }
                for (color, glyphs, own) in pieces {
                    let run = Run {
                        font: font.clone(),
                        size,
                        place: *place,
                        glyphs,
                        paint: color.into(),
                        outline: outline.clone().filter(|_| own.is_none()),
                        hidden: own.is_some(),
                    };
                    let stand = run.stand(&run.glyphs[0]);
                    all.push(Item::Letters(Arc::new(run)));
                    all.extend(own.map(|item| moved(item, &stand)));
                }
            }
        }
    }

    /// The one copy of a font there is.
    fn font(&mut self, mut font: Font) -> Arc<Font> {
        if let Some(same) = self.fonts.iter().find(|have| ***have == font) {
            return same.clone();
        }
        let units = font.face().and_then(|face| face.head().ok());
        font.units = units.map_or(1000.0, |head| f64::from(head.units_per_em).max(1.0));
        let font = Arc::new(font);
        self.fonts.push(font.clone());
        font
    }
}

fn options(align: usize) -> RichLayoutOptions {
    let align = [Alignment::Start, Alignment::Center, Alignment::End][align];
    RichLayoutOptions::new().align(align)
}

/// The same drawing somewhere else.
pub fn moved(item: Item, by: &Matrix) -> Item {
    let area = |area: Area| Area {
        path: area.path.placed(by),
        ..area
    };
    let paint = |paint: Paint| match paint {
        Paint::Ramp(ramp) => Paint::Ramp(Arc::new(Ramp {
            place: by.after(&ramp.place),
            ..Ramp::clone(&ramp)
        })),
        plain => plain,
    };
    let all =
        |items: Vec<Item>| -> Vec<Item> { items.into_iter().map(|item| moved(item, by)).collect() };
    let long = by.scale();
    match item {
        Item::Fill(inside, tone) => Item::Fill(area(inside), paint(tone)),
        Item::Line(path, pen, tone) => Item::Line(
            path.placed(by),
            Pen {
                width: pen.width * long,
                dashes: pen.dashes.iter().map(|v| v * long).collect(),
                start: pen.start * long,
                ..pen
            },
            paint(tone),
        ),
        Item::Letters(run) => Item::Letters(Arc::new(Run {
            font: run.font.clone(),
            place: by.after(&run.place),
            glyphs: run.glyphs.clone(),
            paint: paint(run.paint.clone()),
            outline: run.outline.clone().map(|(w, tone)| (w, paint(tone))),
            ..*run
        })),
        Item::Photo(photo, place) => Item::Photo(photo, by.after(&place)),
        Item::Placed(items, place) => Item::Placed(items, by.after(&place)),
        Item::Soft(Soft::Shadow {
            of,
            by: away,
            blur,
            tone,
        }) => Item::Soft(Soft::Shadow {
            of: all(of),
            by: [
                by.0[0] * away[0] + by.0[2] * away[1],
                by.0[1] * away[0] + by.0[3] * away[1],
            ],
            blur: blur * long,
            tone,
        }),
        Item::Soft(Soft::Ink { stroke, tone, seed }) => Item::Soft(Soft::Ink {
            stroke: Arc::new(stroke.mapped(|[x, y, r]| {
                let [x, y] = by.at([x, y]);
                [x, y, r * long]
            })),
            tone,
            seed,
        }),
        Item::Group(group) => Item::Group(Box::new(Group {
            items: all(group.items),
            clip: group.clip.into_iter().map(area).collect(),
            holes: all(group.holes),
            mask: group.mask.map(|(items, bright)| (all(items), bright)),
            ..*group
        })),
    }
}

/// The same drawing without its colours.
pub fn greyed(item: Item) -> Item {
    let grey = |tone: Tone| {
        let [_, r, g, b] = tone.rgb.to_be_bytes().map(f64::from);
        let grey = (0.2126 * r + 0.7152 * g + 0.0722 * b).round() as u32;
        Tone {
            rgb: grey * 0x01_0101,
            ..tone
        }
    };
    recoloured(item, &grey, &|photo| photo.adjust[2] = -1.0)
}

/// The same drawing in other colours.
fn recoloured(item: Item, tone: &dyn Fn(Tone) -> Tone, photo: &dyn Fn(&mut Photo)) -> Item {
    let again = |item| recoloured(item, tone, photo);
    let paint = |paint: Paint| match paint {
        Paint::Plain(own) => Paint::Plain(tone(own)),
        Paint::Ramp(ramp) => Paint::Ramp(Arc::new(Ramp {
            stops: ramp.stops.iter().map(|s| (s.0, tone(s.1))).collect(),
            ..Ramp::clone(&ramp)
        })),
    };
    match item {
        Item::Fill(area, own) => Item::Fill(area, paint(own)),
        Item::Line(path, pen, own) => Item::Line(path, pen, paint(own)),
        Item::Letters(run) => Item::Letters(Arc::new(Run {
            font: run.font.clone(),
            glyphs: run.glyphs.clone(),
            paint: paint(run.paint.clone()),
            outline: run.outline.clone().map(|(w, own)| (w, paint(own))),
            ..*run
        })),
        Item::Photo(mut own, place) => {
            photo(&mut own);
            Item::Photo(own, place)
        }
        Item::Soft(Soft::Shadow {
            of,
            by,
            blur,
            tone: own,
        }) => Item::Soft(Soft::Shadow {
            of,
            by,
            blur,
            tone: tone(own),
        }),
        Item::Soft(Soft::Ink {
            stroke,
            tone: own,
            seed,
        }) => Item::Soft(Soft::Ink {
            stroke,
            tone: tone(own),
            seed,
        }),
        Item::Group(mut group) => {
            let items = std::mem::take(&mut group.items);
            group.items = items.into_iter().map(again).collect();
            Item::Group(group)
        }
        Item::Placed(items, place) => {
            let items = items.iter().map(|item| Arc::new(again(Item::clone(item))));
            Item::Placed(Arc::new(items.collect()), place)
        }
    }
}

/// Artwork as its steps, where a picture has pixels.
fn artwork(photo: &Photo, place: &Matrix) -> Option<Item> {
    let art = photo.picture.art.as_ref()?;
    let mut items = art.steps();
    if photo.is_toned() {
        let tone = |own: Tone| {
            let [r, g, b, _] = photo.toned(super::pixels::laid(Tone { alpha: 1.0, ..own }, 1.0));
            let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            Tone {
                rgb: u32::from_be_bytes([0, byte(r), byte(g), byte(b)]),
                ..own
            }
        };
        let inner = |own: &mut Photo| (own.adjust, own.invert) = (photo.adjust, photo.invert);
        let all = items
            .iter()
            .map(|item| Arc::new(recoloured(Item::clone(item), &tone, &inner)));
        items = Arc::new(all.collect());
    }
    let [l, t, r, b] = photo.crop;
    let across = 1.0 / (1.0 - l - r).max(1e-6);
    let down = 1.0 / (1.0 - t - b).max(1e-6);
    let [w, h] = art.size;
    let own = Matrix([across / w, 0.0, 0.0, down / h, -l * across, -t * down]);
    let item = Item::Placed(items, place.after(&own));
    Some(if photo.crop == [0.0; 4] {
        item
    } else {
        let path = Path::rect([0.0, 0.0, 1.0, 1.0]).placed(place);
        Group::clipped(vec![item], Area { path, even: false })
    })
}

/// Where the lines of a paragraph show a part of its words: the box, and the offset and height of
/// the line under and through them, where they stand, and from where to where to underline them.
fn stretches<'a>(
    laid: &'a BrokenParagraph,
    said: &'a str,
    range: &std::ops::Range<usize>,
    at: P,
) -> impl Iterator<Item = ([f64; 4], [P; 4])> + use<'a> {
    let range = range.clone();
    laid.lines().filter_map(move |line| {
        let mut across: Option<[f64; 2]> = None;
        let mut under_them: Option<[f64; 2]> = None;
        let wrapped = matches!(line.break_reason(), BreakReason::Regular | BreakReason::Emergency);
        let own = line.text_range();
        let words = said.get(own.clone()).filter(|_| wrapped);
        let end = words.map_or(own.end, |words| own.start + words.trim_end().len());
        for run in line.glyph_runs() {
            let mut x = f64::from(run.offset());
            for cluster in run.visual_clusters() {
                let next = x + f64::from(cluster.advance());
                if range.contains(&cluster.text_range().start) {
                    let [from, to] = across.unwrap_or([x, next]);
                    across = Some([from.min(x), to.max(next)]);
                    if cluster.text_range().start < end {
                        let [from, to] = under_them.unwrap_or([x, next]);
                        under_them = Some([from.min(x), to.max(next)]);
                    }
                }
                x = next;
            }
        }
        let [from, to] = across?;
        let first = line.glyph_runs().next()?;
        let metrics = first.metrics();
        let or = |v: f32, usual: f64| if v == 0.0 { usual } else { f64::from(v) };
        // As Rune draws them.
        let thick = (f64::from(first.font_size()) * 0.1).max(1.0);
        let under = -(thick / 2.0).ceil();
        let through = or(
            metrics.strikethrough_offset,
            f64::from(metrics.ascent) * 0.32,
        );
        let base = at[1] + f64::from(line.baseline());
        let (top, foot) = (f64::from(line.top()), f64::from(line.bottom()));
        Some((
            [at[0] + from, at[1] + top, at[0] + to, at[1] + foot],
            [
                [under, thick.floor()],
                [through, or(metrics.strikethrough_size, 1.0).max(0.5)],
                [base, 0.0],
                under_them.unwrap_or_default().map(|x| at[0] + x),
            ],
        ))
    })
}

/// From the top left corner of a frame that is not mirrored to the board.
fn corner(frame: &Frame) -> Matrix {
    let still = Frame {
        flip: [false; 2],
        ..*frame
    };
    Matrix::of(&still).after(&Matrix::moved(frame.size.map(|v| -v / 2.0)))
}

/// Puts the shadow of what is there behind it.
fn shade(all: &mut Vec<Item>, by: P, blur: f64, color: Color) {
    if all.is_empty() || color.a <= 0.0 {
        return;
    }
    let shadow = Soft::Shadow {
        of: all.clone(),
        by,
        blur,
        tone: color.into(),
    };
    all.insert(0, Item::Soft(shadow));
}

fn picture(body: &ImageBody, frame: &Frame, ink: Color) -> Vec<Item> {
    let look = &body.look;
    let [w, h] = frame.size;
    let place = Matrix::of(frame).after(&Matrix([w, 0.0, 0.0, h, -w / 2.0, -h / 2.0]));
    let photo = Photo {
        picture: body.picture.clone(),
        crop: look.crop().map(|v| v / 100.0),
        adjust: [look.brightness, look.contrast, look.saturation, look.warmth].map(|v| v / 100.0),
        invert: look.invert,
        hard: look.pixels,
    };
    let corner = corner(frame);
    let radius = look.radius.min(w.min(h) / 2.0);
    let rect = [0.0, 0.0, w, h];
    let own = artwork(&photo, &place).unwrap_or(Item::Photo(photo, place));
    let mut all = vec![own];
    if radius > 0.0 {
        let path = Path::rounded(rect, [radius; 4]).placed(&corner);
        all = vec![Group::clipped(all, Area { path, even: false })];
    }
    let boxed = Boxed {
        rect,
        radius,
        fill: None,
        border: (look.border > 0.0)
            .then(|| (look.border, look.border_color.map_or(ink, Color::srgb))),
    };
    all.extend(boxed.front(&corner));
    if look.shadow {
        let color = look
            .shadow_color
            .map_or(ink, Color::srgb)
            .alpha((look.shadow_opacity / 100.0) as f32);
        shade(
            &mut all,
            [look.shadow_x, look.shadow_y],
            look.shadow_blur,
            color,
        );
    }
    all
}

fn mark(mark: &Mark, place: &Matrix) -> Item {
    match mark {
        Mark::Area(points, color) => {
            let path = Path::poly(points.iter().copied(), true).placed(place);
            Item::fill(path, *color)
        }
        Mark::Line(points, width, color) => {
            let path = Path::poly(points.iter().copied(), false).placed(place);
            let pen = if points.len() == 2 {
                Pen::flat(*width)
            } else {
                Pen::round(*width)
            };
            Item::Line(path, pen, (*color).into())
        }
        Mark::Bar([x, y, w, h], radii, color) => {
            let path = Path::rounded([*x, *y, x + w, y + h], *radii).placed(place);
            Item::fill(path, *color)
        }
        Mark::Dot(at, radius, color) => {
            let mut path = Path::default();
            path.circle(*at, radius.max(0.5));
            Item::fill(path.placed(place), *color)
        }
    }
}

fn gradient(body: &ShapeBody, frame: &Frame, ink: Color) -> Ramp {
    let look = &body.look;
    let [w, h] = frame.size;
    // Colours mix in linear light on the board and in written numbers elsewhere, so there are
    // enough of them on the way for the difference not to show.
    let sampled = rune::shape::Gradient::linear([0.0; 2], [1.0, 0.0], body.stops(ink));
    let stops = (0..=16).map(|i| {
        let t = f64::from(i) / 16.0;
        (t, sampled.sample(t as f32).into())
    });
    let stops = stops.collect();
    match look.ramp {
        Way::Linear => {
            let (sin, cos) = look.ramp_angle.to_radians().sin_cos();
            let k = ((w * cos).abs() + (h * sin).abs()) / 2.0;
            Ramp {
                from: [-cos * k, -sin * k],
                to: [cos * k, sin * k],
                radii: None,
                place: Matrix::of(frame),
                stops,
                on: [true; 2],
            }
        }
        Way::Radial => {
            let size = [w, h].map(|v| (v / 2.0 * look.spread / 100.0).max(1e-3));
            Ramp {
                from: [0.0; 2],
                to: [0.0; 2],
                radii: Some([0.0, 1.0]),
                place: Matrix::of(frame).after(&Matrix::scaled(size)),
                stops,
                on: [true; 2],
            }
        }
    }
}

fn pattern(body: &ShapeBody, frame: &Frame, ink: Color) -> Vec<Item> {
    let look = &body.look;
    let (mut dots, mut lines) = (Path::default(), Path::default());
    let mut checks = Path::default();
    for line in body.pattern(frame.size, 0.5) {
        let points = line.iter().map(|p| frame.to_world(*p));
        match line.len() {
            1 => dots.circle(frame.to_world(line[0]), look.pattern_weight / 2.0),
            4 if look.pattern == Pattern::Checks => checks.push(points, true),
            _ => lines.push(points, false),
        }
    }
    let paint = Paint::from(body.pattern_ink(ink));
    let mut all = Vec::new();
    for path in [dots, checks] {
        if !path.0.is_empty() {
            all.push(Item::fill(path, paint.clone()));
        }
    }
    if !lines.0.is_empty() {
        all.push(Item::Line(lines, Pen::flat(look.pattern_weight), paint));
    }
    all
}

/// The outline of a shape and the heads of a line.
fn lines(body: &ShapeBody, frame: &Frame, paint: Paint) -> Vec<Item> {
    let look = &body.look;
    let place = Matrix::of(frame);
    let end = match look.cap {
        _ if look.dash == Dash::Dotted => End::Round,
        Cap::Round => End::Round,
        Cap::Flat => End::Flat,
        Cap::Square => End::Square,
    };
    let pen = Pen {
        end,
        corner: match look.join {
            Join::Round => Corner::Round,
            Join::Sharp => Corner::Sharp,
            Join::Bevel => Corner::Bevel,
        },
        ..Pen::round(look.width)
    };
    let flat = body.flat(frame.size, 8.0);
    let mut all = Vec::new();
    let parted = flat.runs.first().and_then(|run| body.parted(frame, &run.points));
    if let Some(parted) = parted {
        for points in parted {
            let points: Vec<P> = points.iter().map(|p| place.at(*p)).collect();
            let mut pen = pen.clone();
            if look.dash != Dash::Solid {
                pen.dashes = look.dashes(look.width, None);
            }
            all.push(Item::Line(Path::poly(points, false), pen, paint.clone()));
        }
    } else if look.dash == Dash::Solid && flat.heads.is_empty() {
        let outline = body.outline(frame.size);
        let mut path = Path::of(&outline, true);
        path.0.extend(Path::of(&outline, false).0);
        if path.0.len() > 1 {
            all.push(Item::Line(path.placed(&place), pen.clone(), paint.clone()));
        }
    } else {
        for run in &flat.runs {
            let mut points: Vec<P> = run.points.iter().map(|p| place.at(*p)).collect();
            let mut pen = pen.clone();
            let dashed = look.dash != Dash::Solid;
            if dashed {
                if run.closed {
                    points.extend(points.first().copied());
                }
                let long = |p: &[P]| (p[0][0] - p[1][0]).hypot(p[0][1] - p[1][1]);
                let total = points.windows(2).map(long).sum();
                pen.dashes = look.dashes(look.width, run.closed.then_some(total));
            }
            let path = Path::poly(points, run.closed && !dashed);
            all.push(Item::Line(path, pen, paint.clone()));
        }
    }
    for part in &flat.heads {
        let path = Path::poly(part.points.iter().copied(), part.closed || part.filled);
        let path = path.placed(&place);
        all.push(if part.filled {
            Item::fill(path, paint.clone())
        } else {
            let pen = Pen {
                end: End::Flat,
                corner: Corner::Sharp,
                ..Pen::round(look.width)
            };
            Item::Line(path, pen, paint.clone())
        });
    }
    // What shows through must not show twice where a line and its head meet.
    let thin = matches!(&paint, Paint::Plain(tone) if tone.alpha < 1.0);
    if thin && all.len() > 1 {
        return vec![once(all, &paint)];
    }
    all
}

/// Paints all of some steps as one, as thinly as `paint` is.
fn once(items: Vec<Item>, paint: &Paint) -> Item {
    let Paint::Plain(tone) = paint else {
        return Item::Group(Box::new(Group::of(items)));
    };
    let full = Paint::Plain(Tone {
        alpha: 1.0,
        ..*tone
    });
    let items = items.into_iter().map(|item| match item {
        Item::Fill(area, _) => Item::Fill(area, full.clone()),
        Item::Line(path, pen, _) => Item::Line(path, pen, full.clone()),
        other => other,
    });
    Item::Group(Box::new(Group {
        alpha: tone.alpha,
        ..Group::of(items.collect())
    }))
}

/// Ink on the board, as shapes if it has sharp edges.
pub fn inked(stroke: &Stroke, color: Color, seed: u64) -> Vec<Item> {
    let look = &stroke.look;
    if look.stamped() || look.hardness < 100.0 || look.needs_layer() {
        return vec![Item::Soft(Soft::Ink {
            stroke: Arc::new(stroke.clone()),
            tone: color.into(),
            seed,
        })];
    }
    ribbons(stroke, color.into())
}

/// A formula as filled outlines, so it needs no fonts wherever it goes.
fn formula(body: &MathBody, frame: &Frame, ink: Color) -> Vec<Item> {
    let look = &body.look;
    let place = corner(frame);
    let own = look.ink(ink);
    let boxed = Boxed {
        rect: [0.0, 0.0, frame.size[0], frame.size[1]],
        radius: look.radius,
        fill: (look.fill_opacity > 0.0).then(|| {
            let alpha = (look.fill_opacity / 100.0) as f32;
            look.fill.map_or(ink, Color::srgb).alpha(alpha)
        }),
        border: (look.border > 0.0)
            .then(|| (look.border, look.border_color.map_or(own, Color::srgb))),
    };
    let mut all: Vec<Item> = boxed.back(&place).into_iter().collect();
    let backed = !all.is_empty();
    let to = place.after(&body.place(1.0));
    let letters = body.set();
    let letters = letters.parts.iter();
    let letters = letters.map(|(color, path)| Item::fill(path.placed(&to), color.unwrap_or(own)));
    let shadow = Color::BLACK.alpha((look.shadow_opacity / 100.0) as f32);
    if look.shadow && backed {
        shade(&mut all, [0.0, look.shadow_y], look.shadow_blur, shadow);
    }
    all.extend(letters);
    all.extend(boxed.front(&place));
    if look.shadow && !backed {
        shade(&mut all, [0.0, look.shadow_y], look.shadow_blur, shadow);
    }
    all
}

/// Ink with sharp edges: lines where it is evenly wide, and outlines where it is not.
pub fn ribbons(stroke: &Stroke, paint: Paint) -> Vec<Item> {
    let mut all = Vec::new();
    let mut path = Path::default();
    for piece in stroke.ribbons() {
        let samples = piece.samples();
        let r = samples[0][2];
        let even = samples.iter().all(|s| (s[2] - r).abs() < r * 1e-3);
        if even && samples.len() > 1 {
            all.push(Item::Line(
                curve(samples),
                Pen::round(2.0 * r),
                paint.clone(),
            ));
        } else {
            let line = piece.thread([0.0; 2], FINE);
            let line: Vec<[f64; 3]> = line.iter().map(|p| p.map(|v| v / FINE)).collect();
            ribbon(&line, &mut path);
        }
    }
    if !path.0.is_empty() {
        all.push(Item::fill(path, paint.clone()));
    }
    let thin = matches!(&paint, Paint::Plain(tone) if tone.alpha < 1.0);
    if thin && all.len() > 1 {
        return vec![once(all, &paint)];
    }
    all
}

/// The curve ink follows between the middles of its samples.
fn curve(samples: &[[f64; 3]]) -> Path {
    let at = |i: usize| [samples[i][0], samples[i][1]];
    let middle = |a: P, b: P| [0, 1].map(|i| (a[i] + b[i]) / 2.0);
    let last = samples.len() - 1;
    let mut path = Path(vec![Step::Move(at(0))]);
    path.0.push(Step::Line(middle(at(0), at(1))));
    for i in 1..last {
        let (from, by, to) = (middle(at(i - 1), at(i)), at(i), middle(at(i), at(i + 1)));
        let near = |p: P| [0, 1].map(|k| p[k] + (by[k] - p[k]) * 2.0 / 3.0);
        path.0.push(Step::Curve(near(from), near(to), to));
    }
    path.0.push(Step::Line(at(last)));
    path
}

/// The outline of a line that is not as wide everywhere. It goes around in overlapping pieces that
/// all run the same way, so nothing it covers twice becomes a hole.
pub fn ribbon(line: &[[f64; 3]], out: &mut Path) {
    let mut points: Vec<[f64; 3]> = Vec::with_capacity(line.len());
    for p in line {
        match points.last_mut() {
            Some(last) if (last[0] - p[0]).hypot(last[1] - p[1]) < 1e-4 => {
                last[2] = last[2].max(p[2]);
            }
            _ => points.push(*p),
        }
    }
    let count = points.len();
    if count < 2 {
        if let Some([x, y, r]) = points.first() {
            out.circle([*x, *y], *r);
        }
        return;
    }
    let ways: Vec<P> = points
        .windows(2)
        .map(|p| {
            let by = [p[1][0] - p[0][0], p[1][1] - p[0][1]];
            let long = by[0].hypot(by[1]);
            by.map(|v| v / long)
        })
        .collect();
    let side = |i: usize, way: P, by: f64| -> P {
        let [x, y, r] = points[i];
        [x - way[1] * r * by, y + way[0] * r * by]
    };
    // The way at a point between two stretches is halfway between theirs.
    let mean = |i: usize| -> P {
        let sum = [0, 1].map(|k| ways[i - 1][k] + ways[i][k]);
        let long = sum[0].hypot(sum[1]).max(1e-9);
        sum.map(|v| v / long)
    };
    let mut ends = vec![false; count];
    (ends[0], ends[count - 1]) = (true, true);
    for i in 1..count - 1 {
        let (a, b) = (ways[i - 1], ways[i]);
        ends[i] = a[0] * b[0] + a[1] * b[1] < 0.94;
    }
    for i in 0..count - 1 {
        let [from, to] = [i, i + 1].map(|k| if ends[k] { ways[i] } else { mean(k) });
        let folds = [1.0, -1.0].into_iter().any(|by| {
            let (a, b) = (side(i, from, by), side(i + 1, to, by));
            (b[0] - a[0]) * ways[i][0] + (b[1] - a[1]) * ways[i][1] <= 0.0
        });
        if folds {
            (ends[i], ends[i + 1]) = (true, true);
        }
    }
    let mut from = 0;
    while from < count - 1 {
        let to = (from + 1..count).find(|i| ends[*i]).unwrap_or(count - 1);
        let way = |i: usize| {
            if i == from {
                ways[from]
            } else if i == to {
                ways[to - 1]
            } else {
                mean(i)
            }
        };
        let start = out.0.len();
        out.push((from..=to).map(|i| side(i, way(i), 1.0)), false);
        half(points[to], way(to), out);
        for i in (from..to).rev() {
            out.0.push(Step::Line(side(i, way(i), -1.0)));
        }
        half(points[from], way(from).map(|v| -v), out);
        out.0.push(Step::Close);
        debug_assert!(out.0.len() > start);
        from = to;
    }
}

/// Half a circle around the end of a line, from its left to its right.
fn half([x, y, r]: [f64; 3], [dx, dy]: P, out: &mut Path) {
    let k = 0.552_284_749_8;
    // Along the line, and to its left.
    let at = |along: f64, left: f64| {
        [
            x + (dx * along - dy * left) * r,
            y + (dy * along + dx * left) * r,
        ]
    };
    out.0.extend([
        Step::Curve(at(k, 1.0), at(1.0, k), at(1.0, 0.0)),
        Step::Curve(at(1.0, -k), at(k, -1.0), at(0.0, -1.0)),
    ]);
}
