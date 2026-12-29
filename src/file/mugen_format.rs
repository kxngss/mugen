//! What a `.mugen` file holds. It begins with a mark, the version of the format, and a sum over
//! the rest that tells whether it is whole. Then come the length of a JSON text, the text, and the
//! bytes it points into: ink as numbers, and the own files of pictures and sounds.

use crate::canvas::Page;
use crate::canvas::camera::{MAX_ZOOM, MIN_ZOOM};
use crate::file::progress::{self, Doing};
use crate::object::audio::{AudioBody, Sound};
use crate::object::frame::Frame;
use crate::object::image::{ImageBody, Picture};
use crate::object::ink::Stroke;
use crate::object::{Body, Cut, Guard, Object, Veil, audio, data, fresh, image, math, shape, text};
use crate::pages::layers::Stack;
use crate::pages::paper::Paper;
use crate::tools::image::decode as decode_picture;
use rune::rune_json::{Value, json, parse_owned, to_vec};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MARK: [u8; 8] = *b"MUGEN\r\n\0";
/// Goes up with every change to what files hold, even a new setting: an older Mugen would drop what
/// it does not know the next time it saves. Reading goes on for every version up to this one, and a
/// setting that a file does not mention is as usual.
const VERSION: u32 = 8;

/// Everything that is saved.
pub struct Board {
    pub pages: Vec<Page>,
    pub active: usize,
    /// The number the next new page gets.
    pub next: usize,
    /// The settings new pages start with.
    pub template: Paper,
}

impl Board {
    /// One with an empty page.
    pub fn new() -> Self {
        let page = Page {
            version: fresh(),
            ..Page::new(1, Paper::default())
        };
        Self {
            pages: vec![page],
            active: 0,
            next: 2,
            template: Paper::default(),
        }
    }
}

/// Why a file was not opened.
#[derive(Debug)]
pub enum Refused {
    NotMugen,
    Newer,
    Damaged,
    Picture,
    Disk(io::Error),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&match self {
            Self::NotMugen => tr!("file.format.this_file_is_not_a_mugen_board").into(),
            Self::Newer => tr!("file.format.this_board_was_saved_by_a_newer").into(),
            Self::Damaged => tr!("infinity.the_file_is_damaged_so_it_cannot").into(),
            Self::Picture => tr!("file.format.one_of_its_pictures_cannot_be_shown").into(),
            Self::Disk(error) => plain(error),
        })
    }
}

/// What went wrong with a file, in plain words.
pub fn plain(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => {
            tr!("file.format.the_disk_is_full").into()
        }
        io::ErrorKind::NotFound => tr!("file.format.the_file_its_folder_or_its_drive").into(),
        io::ErrorKind::PermissionDenied => tr!("file.format.mugen_may_not_use_this_file_or").into(),
        io::ErrorKind::ReadOnlyFilesystem => {
            tr!("file.format.this_place_can_only_be_read_from").into()
        }
        _ => tr!("file.format.the_system_says_error", error = error),
    }
}

/// Something that stands in the JSON text.
pub trait Stored: Sized {
    fn store(&self) -> Value;
    fn restore(from: &Value) -> Option<Self>;
}

/// Stores a struct field by field. One that is not listed does not compile, and one a file does
/// not mention is as in `$usual`.
macro_rules! stored {
    ($type:ty { $($field:ident),* $(,)? } or $usual:expr) => {
        $crate::file::stored!($type { $($field),* } or $usual, |_: &mut Self| {});
    };
    // What has to fit together is made to by the last part.
    ($type:ty { $($field:ident),* $(,)? } or $usual:expr, $tidy:expr) => {
        impl $crate::file::Stored for $type {
            fn store(&self) -> rune::rune_json::Value {
                let Self { $($field),* } = self;
                rune::rune_json::Value::Object(vec![
                    $((stringify!($field).to_owned(), $crate::file::Stored::store($field))),*
                ])
            }

            fn restore(from: &rune::rune_json::Value) -> Option<Self> {
                from.as_object()?;
                let mut it: Self = $usual;
                $(if let Some(value) = from.get(stringify!($field)) {
                    it.$field = $crate::file::Stored::restore(value)?;
                })*
                let tidy: fn(&mut Self) = $tidy;
                tidy(&mut it);
                Some(it)
            }
        }
    };
}
pub(crate) use stored;

impl Stored for f64 {
    fn store(&self) -> Value {
        if self.is_finite() {
            Value::Float(*self)
        } else {
            // JSON has no number for it, and one such value must not keep a board from being saved.
            Value::String(self.to_string())
        }
    }

    fn restore(from: &Value) -> Option<Self> {
        from.as_f64().or_else(|| from.as_str()?.parse().ok())
    }
}

impl Stored for bool {
    fn store(&self) -> Value {
        Value::Bool(*self)
    }

    fn restore(from: &Value) -> Option<Self> {
        from.as_bool()
    }
}

macro_rules! whole {
    ($($type:ty),*) => {$(
        impl Stored for $type {
            fn store(&self) -> Value {
                Value::from(*self)
            }

            fn restore(from: &Value) -> Option<Self> {
                from.as_u64()?.try_into().ok()
            }
        }
    )*};
}
whole!(u32, u64, usize);

impl Stored for String {
    fn store(&self) -> Value {
        Value::from(self)
    }

    fn restore(from: &Value) -> Option<Self> {
        from.as_str().map(str::to_owned)
    }
}

impl<T: Stored> Stored for Option<T> {
    fn store(&self) -> Value {
        self.as_ref().map_or(Value::Null, T::store)
    }

    fn restore(from: &Value) -> Option<Self> {
        if from.is_null() {
            Some(None)
        } else {
            T::restore(from).map(Some)
        }
    }
}

impl<T: Stored> Stored for Vec<T> {
    fn store(&self) -> Value {
        Value::Array(self.iter().map(T::store).collect())
    }

    fn restore(from: &Value) -> Option<Self> {
        from.as_array()?.iter().map(T::restore).collect()
    }
}

impl<T: Stored, const N: usize> Stored for [T; N] {
    fn store(&self) -> Value {
        Value::Array(self.iter().map(T::store).collect())
    }

    fn restore(from: &Value) -> Option<Self> {
        Vec::restore(from)?.try_into().ok()
    }
}

impl Stored for &'static shape::Entry {
    fn store(&self) -> Value {
        Value::from(self.id)
    }

    fn restore(from: &Value) -> Option<Self> {
        shape::known(from.as_str()?)
    }
}

stored!(Frame { center, size, angle, flip } or Self::default());
stored!(shape::Bind { object, at } or Self::default());
stored!(Veil { set, shut } or Self::default());
stored!(data::Cell { words, back, bold, align } or Self::default());
stored!(text::parts::Style { color, back, bold, italic, underline, strike, code, link } or Self::default());
stored!(crate::object::ink::Look {
    size, color, opacity, blend, flow, hardness, tip, roundness, angle, pressure, pressure_curve,
    speed, taper_in, taper_out, grain, grain_strength, grain_size, spacing, size_jitter, scatter,
    angle_jitter, flow_jitter, line, dash, gap,
} or Self::default());
stored!(text::Look {
    font, size, weight, italic, underline, strike, color, case, align, down, line_gap, letter_gap,
    paragraph_gap, list, indent, fill, fill_color, fill_opacity, border, border_color, radius,
    padding, shadow, shadow_color, shadow_opacity, shadow_blur, shadow_x, shadow_y, outline,
    outline_color, sizing, overflow, angle, opacity, blend,
} or Self::default());
stored!(shape::Look {
    fill, color, fill_opacity, ramp, color2, ramp_angle, balance, spread, pattern, pattern_color,
    pattern_back, pattern_gap, pattern_weight, pattern_angle, stroke, stroke_color, stroke_opacity,
    width, dash, dash_on, dash_off, cap, join, head_start, head_end, head_size, gap, bend, label_at,
    label_side, shadow,
    shadow_color, shadow_opacity, shadow_blur, shadow_x, shadow_y, opacity, blend, text,
} or Self::default());
stored!(image::Look {
    left, top, right, bottom, radius, border, border_color, brightness, contrast, saturation,
    warmth, invert, pixels, shadow, shadow_color, shadow_opacity, shadow_blur, shadow_x, shadow_y,
    opacity, blend,
} or Self::default());
stored!(audio::Look {
    speed, reverse, looped, volume, color, fill, fill_opacity, radius, opacity, blend,
} or Self::default());
stored!(data::Look {
    form, rows, cols, title, title_size, title_align, header_row, header_col, text, numbers,
    header_weight, header_ink, header_fill, header_opacity, lines, line_width, line_color,
    line_opacity, stripes, stripe_color, stripe_opacity, palette, hue, own, stack, bar, bar_radius,
    smooth, stroke, markers, marker, shade, hole, start, values, percent, legend, names, scale,
    grid, zero, min, max, title_x, title_y, before, after, places, short, fill, fill_opacity,
    border, border_color, radius, shadow, shadow_opacity, shadow_blur, shadow_y, opacity, blend,
} or Self::default());
stored!(math::Look {
    size, color, face, style, align, line_gap, padding, fill, fill_opacity, border, border_color, radius,
    shadow, shadow_opacity, shadow_blur, shadow_y, opacity, blend,
} or Self::default());

impl Stored for Paper {
    fn store(&self) -> Value {
        json!({ "numbers": self.save().store(), "center": self.center.store() })
    }

    fn restore(from: &Value) -> Option<Self> {
        let center: [f64; 2] = get(from, "center")?;
        let paper = Self::load(&get::<Vec<f64>>(from, "numbers")?)?;
        finite(&center).then_some(Self { center, ..paper })
    }
}

pub(crate) fn get<T: Stored>(from: &Value, key: &str) -> Option<T> {
    T::restore(from.get(key)?)
}

fn finite(numbers: &[f64]) -> bool {
    numbers.iter().all(|v| v.is_finite())
}

/// What objects share. It is written once, and they say which it is.
pub(crate) struct Shelf<T> {
    places: HashMap<*const T, usize>,
    pub all: Vec<Arc<T>>,
}

impl<T> Shelf<T> {
    pub fn new() -> Self {
        Self {
            places: HashMap::new(),
            all: Vec::new(),
        }
    }

    pub fn put(&mut self, item: &Arc<T>) -> usize {
        *self.places.entry(Arc::as_ptr(item)).or_insert_with(|| {
            self.all.push(item.clone());
            self.all.len() - 1
        })
    }
}

/// Tells a whole file from one that lost or changed something (FNV-1a).
pub fn sum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |sum, byte| {
        (sum ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The board as the bytes of a file. Ids are only good for one run, so objects go by their place
/// on the page and groups are counted.
pub fn encode(board: &Board) -> io::Result<Vec<u8>> {
    let mut strokes = Shelf::<Stroke>::new();
    let mut pictures = Shelf::<Picture>::new();
    let mut sounds = Shelf::<Sound>::new();
    let mut groups = HashMap::new();
    let mut veils = HashMap::new();
    let mut pages = Vec::new();
    for page in &board.pages {
        // What stands in for somebody's note is nobody's work.
        let real = || page.objects.iter().filter(|o| o.guard != Guard::Cover);
        let places: HashMap<u64, u64> = real().map(|o| o.id).zip(0..).collect();
        let objects = real().map(|object| {
            let mut object = Object::clone(object);
            shape::remap(&mut object, &places);
            // A page that is gone has no place, and what led there leads nowhere.
            object.relink(|link| {
                link.repaged(|id| {
                    let at = board.pages.iter().position(|page| page.id as u64 == id);
                    at.map(|at| at as u64)
                })
            });
            let Object {
                id: _,
                rev: _,
                frame,
                body,
                group,
                locked,
                cuts,
                layer,
                link,
                veil,
                guard: _,
            } = object;
            let count = groups.len();
            let group = group.map(|id| *groups.entry(id).or_insert(count));
            let count = veils.len();
            let veil = veil.map(|veil| Veil {
                set: *veils.entry(veil.set).or_insert(count as u64),
                ..veil
            });
            let cuts: Vec<Value> = cuts
                .iter()
                .map(|cut| json!({ "path": strokes.put(&cut.path), "home": cut.home.store() }))
                .collect();
            let (kind, body) = store_body(
                &body,
                |one| strokes.put(one),
                |one| pictures.put(one),
                |one| sounds.put(one),
            );
            json!({
                "kind": kind,
                "body": body,
                "frame": frame.store(),
                "group": group.store(),
                "locked": locked,
                "cuts": cuts,
                "layer": page.stack.at(layer).unwrap_or(0),
                "link": link.store(),
                "veil": veil.store(),
            })
        });
        let objects: Vec<Value> = objects.collect();
        pages.push(json!({
            "name": &page.name,
            "view": [page.origin[0].store(), page.origin[1].store(), page.zoom.store()],
            "paper": page.paper.store(),
            "color": page.tint.store(),
            "talk": page.talk.store(),
            "layers": page.stack.all.iter().map(Stored::store).collect::<Vec<_>>(),
            "layer": page.stack.at(page.stack.active).unwrap_or(0),
            "objects": objects,
        }));
    }
    let mut bytes: Vec<u8> = Vec::new();
    let mut lay = |part: &[u8]| {
        let from = bytes.len();
        bytes.extend_from_slice(part);
        json!([from, bytes.len()])
    };
    let strokes: Vec<Value> = strokes
        .all
        .iter()
        .map(|stroke| {
            let numbers = stroke.numbers();
            let numbers: Vec<u8> = numbers.iter().flat_map(|n| n.to_le_bytes()).collect();
            json!({ "look": stroke.look.store(), "numbers": lay(&numbers) })
        })
        .collect();
    let pictures: Vec<Value> = pictures.all.iter().map(|p| lay(&p.bytes)).collect();
    let sounds: Vec<Value> = (sounds.all.iter())
        .map(|sound| json!({ "about": sound.about(), "bytes": lay(&sound.bytes) }))
        .collect();
    let text = to_vec(&json!({
        "active": board.active,
        "next": board.next,
        "template": board.template.store(),
        "pages": pages,
        "strokes": strokes,
        "pictures": pictures,
        "sounds": sounds,
    }))
    .map_err(io::Error::other)?;

    let mut rest = (text.len() as u64).to_le_bytes().to_vec();
    rest.extend(text);
    rest.extend(bytes);
    let mut file = MARK.to_vec();
    file.extend(VERSION.to_le_bytes());
    file.extend(sum(&rest).to_le_bytes());
    file.extend(rest);
    Ok(file)
}

/// Reads all of a file, and gives nothing unless all of it makes sense. Waits for the pictures.
pub fn decode(file: &[u8]) -> Result<Board, Refused> {
    let file = file.strip_prefix(&MARK).ok_or(Refused::NotMugen)?;
    let (version, file) = file.split_first_chunk().ok_or(Refused::Damaged)?;
    if u32::from_le_bytes(*version) > VERSION {
        return Err(Refused::Newer);
    }
    let (told, rest) = file.split_first_chunk().ok_or(Refused::Damaged)?;
    if u64::from_le_bytes(*told) != sum(rest) {
        return Err(Refused::Damaged);
    }
    progress::tell(Doing::Unpacking, 0, 0);
    let (root, bytes) = split(rest).ok_or(Refused::Damaged)?;
    let part = |range: &Value| {
        let [from, to] = Stored::restore(range)?;
        bytes.get(from..to)
    };
    let pictures: Option<Vec<Arc<[u8]>>> = root
        .get("pictures")
        .and_then(Value::as_array)
        .and_then(|all| all.iter().map(|range| part(range).map(Arc::from)).collect());
    let pictures = pictures.ok_or(Refused::Damaged)?;
    let pictures = shown(&pictures).ok_or(Refused::Picture)?;
    // Boards had no sounds at first.
    let sounds = root.get("sounds").and_then(Value::as_array);
    let sounds: Option<Vec<Arc<Sound>>> = (sounds.into_iter().flatten())
        .map(|one| {
            let bytes = part(one.get("bytes")?)?;
            Sound::of(one.get("about")?, bytes.into()).map(Arc::new)
        })
        .collect();
    let sounds = sounds.ok_or(Refused::Damaged)?;
    let strokes = root.get("strokes").and_then(Value::as_array);
    let strokes: Option<Vec<Arc<Stroke>>> = strokes.and_then(|all| {
        let read = |stroke: &Value| {
            let (numbers, []) = part(stroke.get("numbers")?)?.as_chunks() else {
                return None;
            };
            let numbers: Vec<f64> = numbers.iter().map(|n| f64::from_le_bytes(*n)).collect();
            Stroke::from_numbers(get(stroke, "look")?, &numbers).map(Arc::new)
        };
        all.iter().map(read).collect()
    });
    strokes
        .and_then(|strokes| board(&root, &strokes, &pictures, &sounds))
        .ok_or(Refused::Damaged)
}

/// The JSON text, and the bytes after it.
fn split(rest: &[u8]) -> Option<(Value, &[u8])> {
    let (length, rest) = rest.split_first_chunk()?;
    let length = usize::try_from(u64::from_le_bytes(*length)).ok()?;
    let (text, bytes) = rest.split_at_checked(length)?;
    let text = std::str::from_utf8(text).ok()?;
    Some((parse_owned(text).ok()?, bytes))
}

/// Pictures from their files. Drawings take a moment each, so several are made at a time.
fn shown(files: &[Arc<[u8]>]) -> Option<Vec<Arc<Picture>>> {
    let images = rune::ImageCache::new(Arc::new(|| {}));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let many = std::thread::available_parallelism().map_or(2, |n| n.get().min(8));
    progress::tell(Doing::Pictures, 0, files.len());
    let told = progress::here();
    let work = || {
        let mut own = Vec::new();
        while let Some((i, bytes)) = {
            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            files.get(i).map(|bytes| (i, bytes))
        } {
            own.push((i, decode_picture(&images, bytes.clone()), bytes));
        }
        let ready = own.into_iter().map(|(i, image, bytes)| {
            image.wait().ok()?;
            let picture = Picture::new(image, bytes.clone())?;
            if let Some(told) = &told {
                told.next();
            }
            Some((i, Arc::new(picture)))
        });
        ready.collect::<Option<Vec<_>>>()
    };
    let mut all = std::thread::scope(|scope| {
        let hands: Vec<_> = (0..many.min(files.len()))
            .map(|_| scope.spawn(work))
            .collect();
        let mut all = Vec::new();
        for hand in hands {
            all.extend(hand.join().ok()??);
        }
        Some(all)
    })?;
    all.sort_by_key(|(i, _)| *i);
    Some(all.into_iter().map(|(_, picture)| picture).collect())
}

fn board(
    root: &Value,
    strokes: &[Arc<Stroke>],
    pictures: &[Arc<Picture>],
    sounds: &[Arc<Sound>],
) -> Option<Board> {
    let mut groups = HashMap::new();
    let mut veils = HashMap::new();
    let mut pages = Vec::new();
    let all = root.get("pages")?.as_array()?;
    for (i, page) in all.iter().enumerate() {
        progress::tell(Doing::Pages, i, all.len());
        let stack = match page.get("layers") {
            Some(all) => {
                let all: Option<Vec<_>> = all.as_array()?.iter().map(Stored::restore).collect();
                Stack::of(all.filter(|all| !all.is_empty())?, get(page, "layer")?)
            }
            // Boards had no layers at first.
            None => Stack::default(),
        };
        let mut ids = HashMap::new();
        let mut objects = Vec::new();
        for from in page.get("objects")?.as_array()? {
            let (stroke, picture) = (
                |i: usize| strokes.get(i).cloned(),
                |i: usize| pictures.get(i).cloned(),
            );
            let sound = |i: usize| sounds.get(i).cloned();
            let body = body(from, stroke, picture, sound)?;
            let mut object = Object::new(get(from, "frame")?, body);
            ids.insert(objects.len() as u64, object.id);
            let group: Option<u64> = get(from, "group")?;
            object.group = group.map(|group| *groups.entry(group).or_insert_with(fresh));
            object.locked = get(from, "locked")?;
            let layer = from.get("layer").map_or(Some(0), usize::restore)?;
            object.layer = stack.all.get(layer)?.id;
            object.link = from.get("link").map_or(Some(None), Stored::restore)?;
            let veil: Option<Veil> = from.get("veil").map_or(Some(None), Stored::restore)?;
            object.veil = veil.map(|veil| Veil {
                set: *veils.entry(veil.set).or_insert_with(fresh),
                ..veil
            });
            object.relink(|link| {
                link.repaged(|place| (place < all.len() as u64).then_some(place + 1))
            });
            for cut in from.get("cuts")?.as_array()? {
                object.cuts.push(Cut {
                    path: strokes.get(get::<usize>(cut, "path")?)?.clone(),
                    home: get(cut, "home")?,
                });
            }
            objects.push(object);
        }
        for object in &mut objects {
            shape::remap(object, &ids);
        }
        let view: [f64; 3] = get(page, "view")?;
        let [x, y, zoom] = view;
        if !finite(&view) {
            return None;
        }
        let mut objects: Vec<_> = objects.into_iter().map(Arc::new).collect();
        stack.settle(&mut objects);
        pages.push(Page {
            id: pages.len() + 1,
            name: get(page, "name")?,
            origin: [x, y],
            zoom: zoom.clamp(MIN_ZOOM, MAX_ZOOM),
            objects,
            stack,
            version: fresh(),
            paper: get(page, "paper")?,
            // Pages had no color at first.
            tint: page.get("color").and_then(Stored::restore).unwrap_or_default(),
            // Nor anything for presenting them.
            talk: page.get("talk").map_or(Some(Default::default()), Stored::restore)?,
        });
    }
    let active = get(root, "active")?;
    Some(Board {
        // A board always has a page.
        active: (active < pages.len()).then_some(active)?,
        next: get::<usize>(root, "next")?.max(pages.len() + 1),
        template: get(root, "template")?,
        pages,
    })
}

/// What kind of object it is and what there is to say about it. What objects share goes where
/// `stroke`, `picture` and `sound` put it.
pub(crate) fn store_body(
    body: &Body,
    mut stroke: impl FnMut(&Arc<Stroke>) -> usize,
    mut picture: impl FnMut(&Arc<Picture>) -> usize,
    mut sound: impl FnMut(&Arc<Sound>) -> usize,
) -> (&'static str, Value) {
    match body {
        Body::Ink { stroke: one, home } => (
            "ink",
            json!({ "stroke": stroke(one), "home": home.store() }),
        ),
        Body::Text(text) => ("text", text.store()),
        Body::Shape(shape) => ("shape", shape.store()),
        Body::Image(ImageBody { picture: one, look }) => (
            "image",
            json!({ "picture": picture(one), "look": look.store() }),
        ),
        Body::Data(data) => ("data", data.store()),
        Body::Math(math) => ("math", math.store()),
        Body::Graph(graph) => ("graph", graph.store()),
        Body::Audio(AudioBody { sound: one, look }) => (
            "audio",
            json!({ "sound": sound(one), "look": look.store() }),
        ),
    }
}

/// The same back from an object's `kind` and `body`.
pub(crate) fn body(
    from: &Value,
    stroke: impl Fn(usize) -> Option<Arc<Stroke>>,
    picture: impl Fn(usize) -> Option<Arc<Picture>>,
    sound: impl Fn(usize) -> Option<Arc<Sound>>,
) -> Option<Body> {
    let body = from.get("body")?;
    Some(match from.get("kind")?.as_str()? {
        "ink" => Body::Ink {
            stroke: stroke(get(body, "stroke")?)?,
            home: get(body, "home")?,
        },
        "text" => Body::Text(Stored::restore(body)?),
        "shape" => Body::Shape(Stored::restore(body)?),
        "image" => Body::Image(ImageBody {
            picture: picture(get(body, "picture")?)?,
            look: get(body, "look")?,
        }),
        "data" => Body::Data(Stored::restore(body)?),
        "math" => Body::Math(Stored::restore(body)?),
        "graph" => Body::Graph(Stored::restore(body)?),
        "audio" => Body::Audio(AudioBody {
            sound: sound(get(body, "sound")?)?,
            look: get(body, "look")?,
        }),
        _ => return None,
    })
}

pub fn read(path: &Path) -> Result<Board, Refused> {
    let mut file = std::fs::File::open(path).map_err(Refused::Disk)?;
    // Whatever else was picked may be huge, and its beginning gives it away.
    let mut bytes = Vec::new();
    let mut start = Read::by_ref(&mut file).take(MARK.len() as u64);
    start.read_to_end(&mut bytes).map_err(Refused::Disk)?;
    if bytes != MARK {
        return Err(Refused::NotMugen);
    }
    let size = file.metadata().map_or(0, |about| about.len());
    progress::read(&mut file, size, &mut bytes).map_err(Refused::Disk)?;
    decode(&bytes)
}

/// Writes the board next to where it goes and then puts it in place, so there is always a whole
/// file: the one before or this one.
// shortcut: every save writes all of the file, pictures included. Append changes instead if
// autosave gets slow or hard on the disk with boards of hundreds of megabytes.
pub fn write(board: &Board, path: &Path) -> io::Result<()> {
    Beside::new(&encode(board)?, path)?.settle()
}

/// A finished file next to the one it takes the place of. It is gone again unless it settles.
pub struct Beside {
    at: PathBuf,
    path: PathBuf,
}

impl Beside {
    pub fn new(bytes: &[u8], path: &Path) -> io::Result<Self> {
        // A link keeps pointing at the file.
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        let mut at = path.clone().into_os_string();
        at.push(format!(".{}.tmp", std::process::id()));
        let beside = Self {
            at: at.into(),
            path,
        };
        let mut file = std::fs::File::create(&beside.at)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(beside)
    }

    /// The same with what another file holds.
    pub fn copy(from: &Path, path: &Path) -> io::Result<Self> {
        let mut at = path.as_os_str().to_owned();
        at.push(format!(".{}.tmp", std::process::id()));
        let beside = Self {
            at: at.into(),
            path: path.to_owned(),
        };
        std::fs::copy(from, &beside.at)?;
        Ok(beside)
    }

    pub fn settle(self) -> io::Result<()> {
        replace(&self.at, &self.path)
    }
}

impl Drop for Beside {
    fn drop(&mut self) {
        // There is none any more once it has settled.
        let _ = std::fs::remove_file(&self.at);
    }
}

/// Virus scanners and sync programs hold on to a file for a moment, which passes.
fn replace(from: &Path, to: &Path) -> io::Result<()> {
    for wait in [10, 40, 160, 320] {
        match std::fs::rename(from, to) {
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                std::thread::sleep(std::time::Duration::from_millis(wait));
            }
            done => return done,
        }
    }
    std::fs::rename(from, to)
}
