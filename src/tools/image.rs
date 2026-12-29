//! Pictures and sounds: opening, dropping and pasting them, and cropping a picture in place.

pub mod picture_menu;

use super::{Tool, Work, audio};
use crate::audio::Refused;
use crate::canvas::Canvas;
use crate::file::progress::{self, Doing, Now};
use crate::file::{Coming, apart};
use crate::object::audio::Sound;
use crate::object::frame::{Frame, View};
use crate::object::image::{ImageBody, Picture, art};
use crate::object::{Body, Object};
use rune::image::{Image, ImageLimits};
use rune::{Cursor, Drag, El, FileDialogOptions, LineCap, Phase, Shape, SurfaceFit, Tx};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::TryRecvError;

pub const TYPES: [&str; 7] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"];
/// Longest side a picture is kept at, in pixels. Larger photos are scaled down as they open.
const SIDE: f32 = 4096.0;
/// The share of the window a new picture takes at most.
const ROOM: f64 = 0.6;

/// What the loader knows pictures and sounds on their way by.
pub const WAIT: &str = "pictures";

/// How far a picture or a sound is.
enum Stage {
    /// Its file is being read on a thread.
    Reading(Coming<io::Result<Vec<u8>>>),
    Decoding(Image, Arc<[u8]>),
    /// A sound is being read and decoded on a thread.
    Listening(Coming<Result<Arc<Sound>, Refused>>),
    Heard(Arc<Sound>),
    Refused(Refused),
    /// There is nothing to be had.
    Lost,
}

/// A picture or a sound on its way to the page.
pub struct Loading {
    stage: Stage,
    name: String,
    /// Where its middle goes in the world, or the middle of the window.
    at: Option<[f64; 2]>,
}

#[cfg(test)]
impl Loading {
    pub fn wait(&self) -> bool {
        matches!(&self.stage, Stage::Decoding(image, _) if image.wait().is_ok())
    }
}

/// Puts a picture that never comes behind those on their way.
#[cfg(test)]
pub fn stall(c: &mut Canvas) {
    let (tell, done) = std::sync::mpsc::channel();
    std::mem::forget(tell);
    let progress = Default::default();
    let stage = Stage::Reading(Coming { done, progress });
    let name = "stalled.png".into();
    c.loading.push(Loading {
        stage,
        name,
        at: None,
    });
}

/// Asks for files and puts them at `at`.
pub fn open(c: &mut Canvas, at: Option<[f64; 2]>, tx: &mut Tx) {
    if c.barred() {
        return;
    }
    let options = FileDialogOptions {
        title: tr!("tools.image.add_pictures").into(),
        ..Default::default()
    }
    .filter(tr!("export.choices.pictures"), &TYPES);
    tx.open_files(options, move |c: &mut Canvas, answer, _| match answer {
        Ok(Some(paths)) => take_files(c, &paths, at),
        Ok(None) => {}
        Err(_) => c.say(tr!("sound.the_file_window_could_not_open")),
    });
}

/// Starts opening the pictures and sounds among `paths`.
pub fn take_files(c: &mut Canvas, paths: &[PathBuf], at: Option<[f64; 2]>) {
    if c.barred() {
        return;
    }
    for path in paths {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if is_one_of(path, &crate::audio::TYPES) {
            let stage = Stage::Listening(audio::listen(path.clone(), name.clone()));
            c.loading.push(Loading { stage, name, at });
            continue;
        }
        if let Some(kind) = crate::formats::Kind::of(path).filter(|kind| kind.is_words()) {
            crate::file::bring(c, kind, path.clone());
            continue;
        }
        if !is_one_of(path, &TYPES) {
            c.say(tr!(
                "tools.image.name_could_not_be_opened_it_is",
                name = name
            ));
            continue;
        }
        let path = path.clone();
        let stage = Stage::Reading(apart(move || {
            let mut file = std::fs::File::open(path)?;
            let size = file.metadata().map_or(0, |about| about.len());
            let mut bytes = Vec::new();
            progress::read(&mut file, size, &mut bytes)?;
            Ok(bytes)
        }));
        c.loading.push(Loading { stage, name, at });
    }
}

/// Whether there are sounds on their way too.
fn mixed(all: &[Loading]) -> bool {
    let sound = |l: &Loading| {
        matches!(
            l.stage,
            Stage::Listening(_) | Stage::Heard(_) | Stage::Refused(_)
        )
    };
    all.iter().any(sound)
}

/// What to call the pictures and sounds that are on their way.
pub fn called(c: &Canvas) -> Option<String> {
    match &c.loading[..] {
        [] => None,
        [one] => Some(format!("“{}”", one.name)),
        all if mixed(all) => Some(tr!("tools.image.count_files", count = all.len())),
        all => Some(tr!("tools.image.count_pictures", count = all.len())),
    }
}

/// The pictures on their way, for the loader, and how far they are. One on its own is followed
/// through its file, and several are counted.
pub fn waits(c: &Canvas) -> Option<(String, Now)> {
    let now = match &c.loading[..] {
        [] => return None,
        [one] => match &one.stage {
            Stage::Reading(coming) => coming.progress.now(),
            Stage::Listening(coming) => coming.progress.now(),
            _ => Now::new(Doing::Pictures, 0, 1),
        },
        all => {
            let done = all.iter().filter(|l| l.stage.over()).count();
            let doing = if mixed(all) {
                Doing::Files
            } else {
                Doing::Pictures
            };
            Now::new(doing, done, all.len())
        }
    };
    Some((WAIT.into(), now))
}

impl Stage {
    fn over(&self) -> bool {
        match self {
            Self::Reading(_) | Self::Listening(_) => false,
            Self::Decoding(image, _) => image.is_ready() || image.error().is_some(),
            Self::Heard(_) | Self::Refused(_) | Self::Lost => true,
        }
    }

    /// Goes on to decoding once the file is here.
    fn step(&mut self, images: &rune::ImageCache) {
        if let Self::Listening(coming) = self {
            *self = match coming.done.try_recv() {
                Err(TryRecvError::Empty) => return,
                Ok(Ok(sound)) => Self::Heard(sound),
                Ok(Err(why)) => Self::Refused(why),
                // The decoder gave up over it.
                Err(TryRecvError::Disconnected) => Self::Refused(Refused::Damaged),
            };
            return;
        }
        let Self::Reading(coming) = self else { return };
        *self = match coming.done.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Ok(bytes)) => {
                let bytes: Arc<[u8]> = bytes.into();
                Self::Decoding(decode(images, bytes.clone()), bytes)
            }
            Ok(Err(_)) | Err(TryRecvError::Disconnected) => Self::Lost,
        };
    }
}

fn is_one_of(path: &Path, types: &[&str]) -> bool {
    path.extension()
        .is_some_and(|e| types.iter().any(|t| e.eq_ignore_ascii_case(t)))
}

/// Starts decoding a picture. `poll` puts it on the page.
pub fn take(c: &mut Canvas, bytes: impl Into<Arc<[u8]>>, name: String, at: Option<[f64; 2]>) {
    if c.barred() {
        return;
    }
    let bytes = bytes.into();
    let stage = Stage::Decoding(decode(&c.images, bytes.clone()), bytes);
    c.loading.push(Loading { stage, name, at });
}

/// Starts decoding a picture from its file, the way the board shows it.
pub fn decode(images: &rune::ImageCache, bytes: Arc<[u8]>) -> Image {
    if art::is_art(&bytes)
        && let Some(image) = art::base(images, &bytes)
    {
        image
    } else if moves(&bytes) {
        images.load(bytes)
    } else {
        // Cameras go past the size a graphics card takes.
        let limits = ImageLimits::new()
            .with_max_source_side(20_000)
            .with_max_source_pixels(200_000_000);
        let side = [SIDE; 2];
        images.load_resized_with_limits(bytes, side, 1.0, SurfaceFit::Fit, limits)
    }
}

/// Whether a file may be an animation, which has to keep all its frames.
pub fn moves(bytes: &[u8]) -> bool {
    bytes.starts_with(b"GIF8")
        || bytes.get(8..12) == Some(b"WEBP") && bytes.windows(4).take(4096).any(|w| w == b"ANIM")
}

/// Puts pictures and sounds on the page once all of them are decoded, as one step.
pub fn poll(c: &mut Canvas) -> bool {
    for loading in &mut c.loading {
        loading.stage.step(&c.images);
    }
    let done = |l: &Loading| l.stage.over();
    if c.loading.is_empty() || !c.work.is_none() || !c.loading.iter().all(done) {
        return false;
    }
    let (mut new, mut lost) = (Vec::new(), Vec::new());
    for loading in std::mem::take(&mut c.loading) {
        let Loading { stage, name, at } = loading;
        let come = match stage {
            Stage::Decoding(image, bytes) => {
                Picture::new(image, bytes).map(|picture| Come::Picture(Arc::new(picture)))
            }
            Stage::Heard(sound) => Some(Come::Sound(sound)),
            Stage::Refused(why) => {
                lost.push(why.about(&name));
                continue;
            }
            _ => None,
        };
        match come {
            Some(come) => new.push((come, at)),
            None => lost.push(tr!("tools.image.name_could_not_be_opened", name = name)),
        }
    }
    if !new.is_empty() {
        put(c, new);
    }
    // After the edit, which would take the message away.
    if let Some(why) = lost.pop() {
        c.say(why);
    }
    true
}

/// What came of a file.
enum Come {
    Picture(Arc<Picture>),
    Sound(Arc<Sound>),
}

/// Lays pictures and sounds on the page, each a little further than the last, and selects them.
fn put(c: &mut Canvas, come: Vec<(Come, Option<[f64; 2]>)>) {
    c.finish_work();
    // The layer may have been locked while they were on their way.
    if c.barred() {
        return;
    }
    let zoom = c.zoom();
    let [l, t, r, b] = c.world_view();
    let room = [(r - l) * ROOM, (b - t) * ROOM];
    let new: Vec<Arc<Object>> = come
        .into_iter()
        .enumerate()
        .map(|(i, (come, at))| {
            let natural = match &come {
                Come::Picture(picture) => picture.size,
                Come::Sound(_) => crate::object::audio::SIZE,
            };
            let natural = natural.map(|v| v / zoom);
            let fit = (room[0] / natural[0]).min(room[1] / natural[1]).min(1.0);
            let step = 24.0 * i as f64 / zoom;
            let frame = Frame {
                center: at
                    .unwrap_or([(l + r) / 2.0, (t + b) / 2.0])
                    .map(|v| v + step),
                size: natural.map(|v| v * fit),
                angle: 0.0,
                flip: [false; 2],
            };
            let body = match come {
                Come::Picture(picture) => {
                    let look = c.kit.now.image.clone();
                    Body::Image(ImageBody { picture, look })
                }
                Come::Sound(sound) => audio::body(c, sound),
            };
            Arc::new(Object::new(frame, body))
        })
        .collect();
    c.set_tool(Tool::Select);
    c.selection = new.iter().map(|o| o.id).collect();
    let list = c.objects().iter().cloned().chain(new).collect();
    c.commit_objects(list);
}

/// A click with the tool asks for a picture for that spot.
pub fn drag(c: &mut Canvas, d: &Drag, tx: &mut Tx) {
    match d.phase {
        Phase::Down => c.finish_editing(),
        Phase::Up if !d.cancelled() => {
            let at = c.world([d.x, d.y]);
            open(c, Some(at), tx);
        }
        _ => {}
    }
}

/// A drag while a picture is being cropped.
pub struct Cropping {
    /// The side or corner that moves, or the picture under the crop.
    grip: Option<[f64; 2]>,
    from: [f64; 2],
    before: Arc<Object>,
}

/// The picture being cropped, while it is the only thing selected.
pub fn cropped(c: &Canvas) -> Option<Arc<Object>> {
    let id = c.cropping?;
    let own = c.picked() == Tool::Select && c.selection == [id];
    c.objects()
        .iter()
        .find(|o| own && o.id == id && !o.locked)
        .cloned()
}

/// Whether an object is a picture that can be cropped.
pub fn croppable(object: &Object) -> bool {
    !object.locked && matches!(object.body, Body::Image(_))
}

pub fn start_crop(c: &mut Canvas, id: u64) {
    c.finish_work();
    c.set_tool(Tool::Select);
    c.selection = vec![id];
    c.cropping = Some(id);
}

fn grips(frame: &Frame) -> [([f64; 2], [f64; 2]); 8] {
    let [w, h] = frame.size;
    // Seen from the page: a mirrored picture still has its left side at the left.
    let frame = Frame {
        flip: [false; 2],
        ..*frame
    };
    [
        [0.0, -1.0],
        [1.0, 0.0],
        [0.0, 1.0],
        [-1.0, 0.0],
        [-1.0, -1.0],
        [1.0, -1.0],
        [1.0, 1.0],
        [-1.0, 1.0],
    ]
    .map(|[x, y]| ([x, y], frame.to_world([x * w / 2.0, y * h / 2.0])))
}

fn grip_at(c: &Canvas, frame: &Frame, at: [f64; 2]) -> Option<[f64; 2]> {
    let reach = 12.0 / c.zoom();
    grips(frame)
        .into_iter()
        .map(|(grip, p)| (grip, (p[0] - at[0]).hypot(p[1] - at[1])))
        .filter(|(_, away)| *away <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(grip, _)| grip)
}

/// Takes a drag on the board while a picture is being cropped. A press beside it ends that.
pub fn crop(c: &mut Canvas, d: &Drag) -> bool {
    let at = c.world([d.x, d.y]);
    if d.phase == Phase::Down {
        let Some(object) = cropped(c) else {
            c.cropping = None;
            return false;
        };
        let grip = grip_at(c, &object.frame, at);
        if grip.is_none() && !object.frame.contains(at, 0.0) || d.clicks == 2 {
            c.cropping = None;
            return d.clicks == 2;
        }
        c.work = Work::Crop(Cropping {
            grip,
            from: at,
            before: object,
        });
        return true;
    }
    let Work::Crop(Cropping { grip, from, before }) = &c.work else {
        return false;
    };
    let Body::Image(body) = &before.body else {
        return false;
    };
    if at == *from && c.preview.is_none() {
        // A click changes nothing.
        if d.phase == Phase::Up {
            c.work = Work::None;
        }
        return true;
    }
    // The way of the pointer in the picture, in percent of it.
    let whole = body.whole(&before.frame);
    let (a, b) = (whole.to_local(*from), whole.to_local(at));
    let by = [0, 1].map(|i| (b[i] - a[i]) / whole.size[i].max(1e-9) * 100.0);
    let mut to = body.look.crop();
    match grip {
        Some(grip) => {
            for i in 0..2 {
                let side = if before.frame.flip[i] {
                    -grip[i]
                } else {
                    grip[i]
                };
                if side < 0.0 {
                    to[i] += by[i];
                } else if side > 0.0 {
                    to[i + 2] -= by[i];
                }
            }
        }
        None => {
            for i in 0..2 {
                let by = by[i].clamp(-to[i + 2], to[i]);
                to[i] -= by;
                to[i + 2] += by;
            }
        }
    }
    let inside = grip.is_none();
    let next = before.with(|o| {
        if let Body::Image(body) = &mut o.body {
            if inside {
                // The picture slides under a crop that stays.
                body.look.set_crop(to);
            } else {
                o.frame = body.crop(&o.frame, to);
            }
        }
    });
    super::text::swap(c, next);
    if d.phase == Phase::Up {
        c.work = Work::None;
        if d.cancelled() || d.escaped() {
            c.drop_objects();
        } else {
            c.settle_objects();
        }
    }
    true
}

/// The rest of the picture around the crop, and the corners to drag.
pub fn overlay(c: &Canvas, view: &View) -> Option<[El; 2]> {
    let object = cropped(c)?;
    let Body::Image(body) = &object.body else {
        return None;
    };
    let t = c.theme();
    let accent = c.kit.now.select.accent.map_or(t.accent, rune::Color::srgb);
    let ghost = body
        .ghost(&object.frame, view, c.paper().ink(t))
        .key("crop-ghost")
        .instant_changes()
        .transition(rune::Transition::none());
    let corners = object.frame.corners().map(|p| view.point(p));
    let whole = body.whole(&object.frame).corners().map(|p| view.point(p));
    let mut shape = Shape::new()
        .stroke_styled(
            whole.to_vec(),
            true,
            1.0,
            rune::StrokeStyle::new(),
            accent.alpha(0.5),
        )
        .stroke_styled(
            corners.to_vec(),
            true,
            1.5,
            rune::StrokeStyle::new(),
            accent,
        );
    let (sin, cos) = (object.frame.angle as f32).sin_cos();
    for ([x, y], p) in grips(&object.frame) {
        let p = view.point(p);
        let to = |dx: f32, dy: f32| [p[0] + dx * cos - dy * sin, p[1] + dx * sin + dy * cos];
        let (x, y) = (x as f32, y as f32);
        let arms = if x != 0.0 && y != 0.0 {
            vec![to(-x * 14.0, 0.0), to(0.0, 0.0), to(0.0, -y * 14.0)]
        } else {
            vec![to(-y * 9.0, -x * 9.0), to(y * 9.0, x * 9.0)]
        };
        for (width, color) in [(6.0, t.on_selected), (3.5, accent)] {
            shape = arms.windows(2).fold(shape, |shape, pair| {
                shape.segment(pair[0], pair[1], width, LineCap::Round, color)
            });
        }
    }
    Some([
        ghost,
        super::select::handles::layer(shape)
            .key("crop")
            .transition(rune::Transition::none()),
    ])
}

/// The pointer while a picture is being cropped.
pub fn cursor(c: &Canvas, at: [f64; 2]) -> Option<Cursor> {
    let object = cropped(c)?;
    let grip = match &c.work {
        Work::Crop(work) => work.grip,
        _ => grip_at(c, &object.frame, at),
    };
    Some(match grip {
        Some([x, y]) => super::select::handles::edge_cursor(x, y, object.frame.angle),
        None if matches!(c.work, Work::Crop(_)) => Cursor::Grabbing,
        None if object.frame.contains(at, 0.0) => Cursor::Grab,
        None => Cursor::Default,
    })
}
