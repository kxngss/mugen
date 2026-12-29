//! Pages of a board on sheets of paper: what is printed, how large and where, and the marks around
//! it. The preview shows what comes out of here, and the PDF is written from it.

use super::pdf::{POINTS, Page};
use super::scene::pixels::Canvas;
use super::scene::{Area, Group, Item, Matrix, Painter, Path, Pen, bounds, greyed, marks, mix};
use super::{Drawn, Leaf, Notes, object_builders, simple_strokes};
use crate::interface::theme::Theme;
use crate::object::blend::Blend;
use crate::object::frame::Frame;
use crate::object::image::{ImageBody, Picture};
use crate::object::shape::Fill;
use crate::object::text::parts::Parts;
use crate::object::text::{Look, Sizing};
use crate::object::{AlignX, AlignY, Body, Kind, Object};
use crate::pages::layers::Layer;
use crate::tools::field::choices;
use rune::Color;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// Around what is on an endless page, in points.
const AIR: f64 = 18.0;
/// Crop marks begin this far from the cut, or from the bleed, and are this long.
const MARK_GAP: f64 = 6.0;
const MARK: f64 = 16.0;
/// Most sheets one endless page is spread over.
pub const MOST_TILES: usize = 400;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sheet {
    /// As large as the page is.
    AsPage,
    /// Width and height in points.
    Of([f64; 2]),
}

choices!(
    /// Which way up a sheet is.
    Turn { Auto = "As page", Upright = "Portrait", Wide = "Landscape" }
);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Size {
    #[default]
    Fit,
    /// Covers the sheet, and loses what stands out.
    Fill,
    /// A share of the real size.
    Scale(f64),
}

choices!(
    /// What the paper's colour covers.
    Back { Page = "Page", Sheet = "Whole sheet", None = "None" }
);

choices!(
    /// Where on a sheet its number is.
    Numbers { None = "None", Left = "Left", Middle = "Center", Right = "Right" }
);

/// How pages go on sheets. Lengths are points.
#[derive(Clone, Debug, PartialEq)]
pub struct Press {
    pub sheet: Sheet,
    pub turn: Turn,
    pub size: Size,
    /// Left, top, right and bottom.
    pub margins: [f64; 4],
    /// Whether an endless page goes on as many sheets as it takes, instead of on one.
    pub tiles: bool,
    pub back: Back,
    pub pattern: bool,
    /// Which kinds of object come along, in the order of `Kind`.
    pub kinds: [bool; 7],
    pub grey: bool,
    pub bleed: f64,
    pub crop: bool,
    pub numbers: Numbers,
    /// Whether a number also says how many pages there are.
    pub total: bool,
}

impl Default for Press {
    fn default() -> Self {
        Self {
            sheet: Sheet::AsPage,
            turn: Turn::Auto,
            size: Size::Fit,
            margins: [0.0; 4],
            tiles: false,
            back: Back::Page,
            pattern: true,
            kinds: [true; 7],
            grey: false,
            bleed: 0.0,
            crop: false,
            numbers: Numbers::None,
            total: false,
        }
    }
}

/// The objects of a page that show as steps, each with the layer it is on. They only change when
/// the page does.
pub type Drawing = Vec<(Kind, u64, Arc<Item>)>;

pub fn drawing(painter: &mut Painter, leaf: &Leaf, grey: bool) -> Drawing {
    let ink = Color::srgb(leaf.ink);
    let shown = leaf.stack.shown(&leaf.objects);
    let steps = shown.iter().filter_map(|object| {
        let item = painter.object(object, ink)?;
        let item = if grey { greyed(item) } else { item };
        Some((object.kind(), object.layer, Arc::new(item)))
    });
    steps.collect()
}

/// What is on a layer as one.
fn layered(layer: &Layer, items: Vec<Arc<Item>>) -> Item {
    let items = Item::Placed(Arc::new(items), Matrix::SAME);
    Item::Group(Box::new(Group {
        alpha: layer.opacity / 100.0,
        mix: mix(layer.blend),
        ..Group::of(vec![items])
    }))
}

/// A page on its way to the press: what is on it and what it looks like.
pub struct Plate<'a> {
    pub leaf: &'a Leaf,
    pub drawing: &'a Drawing,
    pub theme: &'a Theme,
}

/// The sheets a page of a board comes out on.
pub fn sheets(plate: &Plate, press: &Press, notes: &mut Notes) -> Vec<Page> {
    let Plate { leaf, drawing, .. } = plate;
    let paper = &leaf.paper;
    let per = POINTS / f64::from(paper.dpi.max(1));
    let taken: Vec<_> = drawing
        .iter()
        .filter(|(kind, ..)| press.kinds[kind.place()])
        .filter_map(|(_, layer, item)| Some((*layer, item, item.bounds()?)))
        .collect();
    // The part of the board that is printed.
    let sheet = paper.sheet();
    let shown = sheet.unwrap_or_else(|| {
        let around = taken.iter().map(|(.., b)| *b).reduce(crate::object::frame::join);
        let air = AIR / per;
        match around {
            Some([l, t, r, b]) => [l - air, t - air, r + air, b + air],
            None => {
                let [w, h] = paper.size.map(|v| v / 2.0);
                [-w, -h, w, h]
            }
        }
    });
    let wide = [shown[2] - shown[0], shown[3] - shown[1]];
    let size = match press.sheet {
        Sheet::AsPage => wide.map(|v| v * per),
        Sheet::Of([w, h]) => {
            let turned = match press.turn {
                Turn::Auto => (wide[0] > wide[1]) != (w > h) && w != h,
                Turn::Upright => w > h,
                Turn::Wide => h > w,
            };
            if turned { [h, w] } else { [w, h] }
        }
    };
    let [l, t, r, b] = press.margins;
    // However wide the margins, something is left in between.
    let pair = |a: f64, b: f64, side: f64| {
        let by = (side * 0.9 / (a + b).max(1e-9)).min(1.0);
        (a * by, side - b * by)
    };
    let ((l, r), (t, b)) = (pair(l, r, size[0]), pair(t, b, size[1]));
    let inner = [r - l, b - t];
    let ratios = [inner[0] / wide[0].max(1e-9), inner[1] / wide[1].max(1e-9)];
    let scale = match press.size {
        Size::Fit => ratios[0].min(ratios[1]),
        Size::Fill => ratios[0].max(ratios[1]),
        Size::Scale(share) => per * share,
    };
    let tiled = press.tiles && sheet.is_none() && press.sheet != Sheet::AsPage;
    let scale = match press.size {
        Size::Scale(_) => scale,
        // Spread out at its real size, unless it is told otherwise.
        _ if tiled => per,
        _ => scale,
    };
    let count = [0, 1].map(|i| {
        let sheets = (wide[i] * scale / inner[i] - 1e-6).ceil().max(1.0);
        if tiled { sheets as usize } else { 1 }
    });
    let count = if count[0] * count[1] > MOST_TILES {
        notes.add(tr!("infinity.press.an_endless_page_needs_more_sheets_than"));
        [count[0].min(20), count[1].min(20)]
    } else {
        count
    };
    let mut all = Vec::new();
    for row in 0..count[1] {
        for column in 0..count[0] {
            // Centred, or for several sheets from the top left on.
            let part = [column, row];
            let corner = [0, 1].map(|i| {
                let from = [l, t][i];
                let long = wide[i] * scale;
                let whole = count[i] as f64 * inner[i];
                from + (whole - long) / 2.0 - part[i] as f64 * inner[i] - shown[i] * scale
            });
            let place = Matrix([scale, 0.0, 0.0, scale, corner[0], corner[1]]);
            let page = one(plate, press, &taken, place, size, [l, t, r, b], shown);
            let name = if count == [1, 1] {
                leaf.name.clone()
            } else {
                format!("{} ({}, {})", leaf.name, row + 1, column + 1)
            };
            all.push(Page { name, ..page });
        }
    }
    // What lies beside a sheet is not on it, which may be news to someone.
    if let Some([l, t, r, b]) = sheet {
        for (.., [x, y, u, v]) in &taken {
            if *x >= r || *y >= b || *u <= l || *v <= t {
                notes.add(tr!(
                    "infinity.press.something_beside_the_sheet_was_left_out"
                ));
            }
        }
    }

    all
}

/// One sheet, with the board where `place` puts it.
fn one(
    plate: &Plate,
    press: &Press,
    taken: &[(u64, &Arc<Item>, [f64; 4])],
    place: Matrix,
    size: [f64; 2],
    inner: [f64; 4],
    shown: [f64; 4],
) -> Page {
    let Plate { leaf, theme, .. } = plate;
    let paper = &leaf.paper;
    let tone = |rgb: u32| {
        let color = Color::srgb(rgb);
        if press.grey { grey(color) } else { color }
    };
    let bleed = press.bleed.max(0.0);
    let gutter = if press.crop {
        bleed + MARK_GAP + MARK
    } else {
        bleed
    };
    // From the sheet that is left after the cut to the one that is printed.
    let shift = Matrix::moved([gutter; 2]);
    let place = shift.after(&place);
    let trim = [gutter, gutter, gutter + size[0], gutter + size[1]];
    let cut = [
        trim[0] - bleed,
        trim[1] - bleed,
        trim[2] + bleed,
        trim[3] + bleed,
    ];
    // Where the page shows. An endless one goes on for as long as there is room.
    let inner = [0, 1, 2, 3].map(|i| inner[i] + gutter);
    let page = match paper.sheet() {
        Some(_) => Path::rect(shown).placed(&place).bounds().unwrap_or(inner),
        None => inner,
    };
    let window = [0, 1, 2, 3].map(|i| {
        let low = i < 2;
        let own = if low {
            page[i].max(inner[i])
        } else {
            page[i].min(inner[i])
        };
        // What reaches the edge of the sheet goes on past the cut.
        if (own - trim[i]).abs() < 0.5 {
            cut[i]
        } else {
            own
        }
    });
    let mut items = Vec::new();
    let fill = tone(leaf.fill);
    match press.back {
        Back::None => {}
        Back::Page => items.push(Item::fill(Path::rect(window), fill)),
        Back::Sheet => items.push(Item::fill(Path::rect(cut), fill)),
    }
    let area = Area {
        path: Path::rect(window),
        even: false,
    };
    let back = place.back().unwrap_or(Matrix::SAME);
    let seen = Path::rect(window).placed(&back).bounds();
    let mut inside = Vec::new();
    // What blends does so with the paper too, which has to be in the same group for that.
    let blends = leaf.objects.iter().any(|o| o.blend() != Blend::Normal)
        || leaf.stack.all.iter().any(|l| l.blend != Blend::Normal);
    if blends && press.back != Back::None {
        inside.push(Item::fill(Path::rect(window), fill));
    }
    if let Some(seen) = seen {
        if press.pattern {
            let mut model = marks(paper, theme, seen);
            if press.grey {
                model = model.into_iter().map(greyed).collect();
            }
            if !model.is_empty() {
                let model = model.into_iter().map(Arc::new).collect();
                inside.push(Item::Placed(Arc::new(model), place));
            }
        }
        let [l, t, r, b] = seen;
        let there: Vec<_> = taken
            .iter()
            .filter(|(.., o)| o[0] < r && o[1] < b && o[2] > l && o[3] > t)
            .collect();
        let runs = there.chunk_by(|a, b| a.0 == b.0).flat_map(|run| {
            let items: Vec<_> = run.iter().map(|(_, item, _)| Arc::clone(item)).collect();
            match leaf.stack.get(run[0].0).filter(|layer| !layer.plain()) {
                Some(layer) => vec![Arc::new(layered(layer, items))],
                None => items,
            }
        });
        let there: Vec<Arc<Item>> = runs.collect();
        if !there.is_empty() {
            inside.push(Item::Placed(Arc::new(there), place));
        }
    }
    if let (Some(border), Back::Page | Back::Sheet) = (paper.border, press.back)
        && paper.sheet().is_some()
    {
        // Just inside the edge, as the board has it.
        let half = 0.75 * place.scale();
        let [l, t, r, b] = page;
        let path = Path::rect([l + half, t + half, r - half, b - half]);
        inside.push(Item::Line(
            path,
            Pen {
                corner: super::scene::Corner::Sharp,
                ..Pen::flat(half * 2.0)
            },
            tone(border).into(),
        ));
    }
    if !inside.is_empty() {
        items.push(Item::Group(Box::new(Group {
            clip: vec![area],
            ..Group::of(inside)
        })));
    }
    if press.crop {
        items.push(crop_marks(trim, bleed));
    }
    Page {
        name: String::new(),
        size: size.map(|v| v + 2.0 * gutter),
        trim: (gutter > 0.0).then_some(trim),
        items,
        board: None,
    }
}

fn grey(color: Color) -> Color {
    match greyed(Item::fill(Path::default(), color)) {
        Item::Fill(_, super::scene::Paint::Plain(tone)) => Color::srgb(tone.rgb),
        _ => color,
    }
}

/// Two short lines at every corner, where the sheet is to be cut.
fn crop_marks([l, t, r, b]: [f64; 4], bleed: f64) -> Item {
    let from = bleed + MARK_GAP;
    let mut path = Path::default();
    for (x, sx) in [(l, -1.0), (r, 1.0)] {
        for (y, sy) in [(t, -1.0), (b, 1.0)] {
            path.push([[x + sx * from, y], [x + sx * (from + MARK), y]], false);
            path.push([[x, y + sy * from], [x, y + sy * (from + MARK)]], false);
        }
    }
    Item::Line(path, Pen::flat(0.25), Color::BLACK.into())
}

/// Writes the number of every sheet on it, once it is known how many there are.
pub fn number(painter: &mut Painter, pages: &mut [Page], press: &Press, inks: &[u32]) {
    let align = match press.numbers {
        Numbers::None => return,
        Numbers::Left => AlignX::Left,
        Numbers::Middle => AlignX::Center,
        Numbers::Right => AlignX::Right,
    };
    let count = pages.len();
    for (i, page) in pages.iter_mut().enumerate() {
        let [w, h] = page.size;
        let [l, _, r, b] = page.trim.unwrap_or([0.0, 0.0, w, h]);
        // In the middle of the margin, or close to the edge if there is none.
        let room = press.margins[3].clamp(28.0, 72.0);
        let side = 24.0f64.min((r - l) / 8.0);
        // The paper's own ink on its colour, and black on what stays white.
        let white = press.back != Back::Sheet && press.margins[3] >= 20.0;
        let own = inks.get(i).copied().unwrap_or(0);
        let ink = Color::srgb(if white { 0 } else { own }).alpha(0.7);
        let look = Look {
            size: 9.0,
            align,
            down: AlignY::Middle,
            sizing: Sizing::Fixed,
            padding: 0.0,
            ..Look::default()
        };
        let words = if press.total {
            format!("{} / {count}", i + 1)
        } else {
            (i + 1).to_string()
        };
        let size = [(r - l - 2.0 * side).max(1.0), room];
        let place = Matrix::moved([l + side, b - room]);
        page.items
            .extend(painter.words(&look, &words, &Parts::default(), size, &place, ink));
    }
}

/// Pages as a board of their own, with only the objects that are `wanted`.
pub fn board(leaves: &[Leaf], wanted: impl Fn(&Leaf, &Object) -> bool) -> Option<Vec<u8>> {
    let pages: Vec<_> = leaves
        .iter()
        .enumerate()
        .map(|(i, leaf)| {
            let mut page = crate::canvas::Page::new(i + 1, leaf.paper);
            page.name = leaf.name.clone();
            let wanted = leaf.objects.iter().filter(|o| wanted(leaf, o));
            page.objects = wanted.cloned().collect();
            page.stack = leaf.stack.clone();
            page.stack.settle(&mut page.objects);
            page
        })
        .collect();
    let board = crate::file::Board {
        next: pages.len() + 1,
        pages,
        active: 0,
        template: leaves.first()?.paper,
    };
    crate::file::encode(&board).ok()
}

/// Pictures of what other programs do not have: artwork, formulas, graphs and sounds, and with `effects` also what
/// they could only hold as something plainer.
pub fn pictures(
    painter: &mut Painter,
    leaves: &[Leaf],
    effects: bool,
    dpi: f64,
    stop: &AtomicBool,
) -> Drawn {
    let wanted = |o: &&Arc<Object>| {
        matches!(&o.body, Body::Image(body) if body.picture.art.is_some())
            || matches!(o.body, Body::Math(_) | Body::Graph(_) | Body::Audio(_))
            || effects && has_effects(o)
    };
    let pictures = object_builders::Pictures::new();
    let mut all = Drawn::new();
    for leaf in leaves {
        for object in leaf.objects.iter().filter(wanted) {
            let Some(item) = painter.object(object, Color::srgb(leaf.ink)) else {
                continue;
            };
            let scale = dpi / f64::from(leaf.paper.dpi.max(1));
            let picture = taken(&pictures, &[item], scale, stop);
            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                return all;
            }
            all.extend(picture.map(|picture| (object.id, picture)));
        }
    }
    all
}

/// A picture of what `items` paint, with `scale` pixels to a point, and the box it fills.
fn taken(
    pictures: &object_builders::Pictures,
    items: &[Item],
    scale: f64,
    stop: &AtomicBool,
) -> Option<(Arc<Picture>, [f64; 4])> {
    let [l, t, r, b] = bounds(items)?;
    let scale = scale.min((16e6 / ((r - l) * (b - t)).max(1e-9)).sqrt());
    let size = [r - l, b - t].map(|v| ((v * scale).ceil() as usize).max(1));
    let mut canvas = Canvas::new(size);
    let place = Matrix([scale, 0.0, 0.0, scale, -l * scale, -t * scale]);
    canvas.draw(items, &place, stop);
    let pixels = canvas.pixels();
    let png = rune::encode_png_rgba8(size[0] as u32, size[1] as u32, &pixels.rgba).ok()?;
    let [w, h] = size.map(|v| v as f64 / scale);
    Some((pictures.decode(png)?, [l, t, l + w, t + h]))
}

/// Objects as one that is a picture of them all, with `scale` pixels to a point of the board.
pub fn flat(objects: &[Arc<Object>], ink: Color, scale: f64) -> Option<Object> {
    let mut painter = Painter::new();
    let items: Vec<Item> = (objects.iter())
        .filter_map(|o| painter.object(o, ink))
        .collect();
    let stop = AtomicBool::new(false);
    let (picture, bounds) = taken(&object_builders::Pictures::new(), &items, scale, &stop)?;
    let look = Default::default();
    let body = Body::Image(ImageBody { picture, look });
    Some(Object::new(Frame::around(bounds), body))
}

/// Whether an object has a look that only Mugen and a PDF can hold.
fn has_effects(object: &Object) -> bool {
    let shadowed = match &object.body {
        Body::Ink { .. } => simple_strokes::is_fancy(object),
        Body::Text(body) => body.look.shadow || body.look.outline > 0.0,
        Body::Shape(body) => {
            body.look.shadow || matches!(body.look.fill, Fill::Gradient | Fill::Pattern)
        }
        Body::Image(body) => {
            let look = &body.look;
            let tones = [look.brightness, look.contrast, look.saturation, look.warmth];
            look.shadow
                || look.invert
                || look.radius > 0.0
                || look.border > 0.0
                || tones != [0.0; 4]
        }
        Body::Data(_) | Body::Math(_) | Body::Graph(_) | Body::Audio(_) => false,
    };
    shadowed || !object.cuts.is_empty() || object.blend() != Blend::Normal
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::pdf::{Settings, Watch, write};
    use crate::formats::tests::board;

    fn made(press: &Press) -> Vec<Page> {
        let mut painter = Painter::new();
        let mut notes = Notes::default();
        let mut all = Vec::new();
        let mut inks = Vec::new();
        for leaf in &board() {
            let plate = Plate {
                leaf,
                drawing: &drawing(&mut painter, leaf, press.grey),
                theme: &Theme::default(),
            };
            all.extend(sheets(&plate, press, &mut notes));
            inks.resize(all.len(), leaf.ink);
        }
        number(&mut painter, &mut all, press, &inks);
        all
    }

    #[test]
    fn a_page_comes_out_on_the_sheet_it_is_told() {
        let near = |a: [f64; 2], b: [f64; 2]| (0..2).all(|i| (a[i] - b[i]).abs() < 0.6);
        let own = made(&Press::default());
        // A4 at 96 pixels an inch, which is 72 points.
        assert!(near(own[1].size, [595.3, 841.9]), "{:?}", own[1].size);
        let a5 = Press {
            sheet: Sheet::Of([420.0, 595.0]),
            margins: [36.0; 4],
            bleed: 9.0,
            crop: true,
            numbers: Numbers::Middle,
            total: true,
            ..Press::default()
        };
        let pages = made(&a5);
        assert_eq!(pages.len(), 2);
        // The first page is wider than tall, so its sheet lies down.
        let marks = 2.0 * (9.0 + MARK_GAP + MARK);
        assert!(near(pages[0].size, [595.0 + marks, 420.0 + marks]));
        assert!(near(pages[1].size, [420.0 + marks, 595.0 + marks]));
        let [l, t, r, b] = pages[1].trim.unwrap();
        assert!(near([r - l, b - t], [420.0, 595.0]));
        // An endless page at its real size takes several.
        let tiles = Press {
            tiles: true,
            crop: false,
            bleed: 0.0,
            ..a5
        };
        let spread = made(&tiles);
        assert!(spread.len() > 2, "{}", spread.len());
        if let Ok(to) = std::env::var("INFINITY_OUT") {
            let grey = made(&Press {
                grey: true,
                back: Back::Sheet,
                ..Press::default()
            });
            for (name, pages) in [
                ("own", own),
                ("a5", pages),
                ("tiles", spread),
                ("grey", grey),
            ] {
                let (bytes, _) = write(&pages, &Settings::default(), &Watch::default()).unwrap();
                std::fs::write(format!("{to}-{name}.pdf"), bytes).unwrap();
            }
        }
    }

    #[test]
    fn kinds_that_are_not_wanted_stay_out() {
        let mut painter = Painter::new();
        let leaf = &board()[0];
        let drawing = drawing(&mut painter, leaf, false);
        let count = |kinds: [bool; 7]| {
            let press = Press {
                kinds,
                pattern: false,
                back: Back::None,
                ..Press::default()
            };
            let plate = Plate {
                leaf,
                drawing: &drawing,
                theme: &Theme::default(),
            };
            let pages = sheets(&plate, &press, &mut Notes::default());
            let Some(Item::Group(group)) = pages[0].items.first() else {
                return 0;
            };
            let Item::Placed(items, _) = &group.items[0] else {
                return 0;
            };
            items.len()
        };
        assert_eq!(count([true; 7]), leaf.objects.len());
        assert_eq!(count([false; 7]), 0);
        for kind in [Kind::Ink, Kind::Math] {
            let mut only = [false; 7];
            only[kind as usize] = true;
            assert_eq!(count(only), 1, "{kind:?}");
        }
    }

    #[test]
    fn effects_become_pictures_for_other_programs() {
        let mut painter = Painter::new();
        let mut leaves = board();
        let soft = crate::object::ink::Look {
            hardness: 10.0,
            size: 12.0,
            ..crate::object::ink::Look::default()
        };
        let ink = object_builders::ink(soft, &[[0.0, 0.0, 6.0], [50.0, 20.0, 6.0]]).unwrap();
        let id = ink.id;
        leaves[0].objects.push(Arc::new(ink));
        let drawn = pictures(&mut painter, &leaves, true, 96.0, &AtomicBool::new(false));
        let (picture, [l, t, r, b]) = &drawn[&id];
        assert!(*l < 0.0 && *t < 0.0 && *r > 50.0 && *b > 20.0);
        assert!(picture.size[0] >= r - l - 1.0);
    }
}
