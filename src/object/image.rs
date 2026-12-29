//! Pictures on the board: which part of one shows, and how.

pub mod art;

use super::blend::Blend;
use super::frame::{Frame, View};
use crate::canvas::page_morph::Thread;
use rune::image::Image;
use rune::{Color, El, ElementShader, ImageFilter, PixelsWrap, ShaderSpec, el};
use std::cell::OnceCell;
use std::sync::Arc;

/// The least of a picture that is left, in percent, however far it is cropped.
const LEAST: f64 = 2.0;

/// Everything about a picture but the picture. Lengths are board points, shares are percentages.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// What is cut off at the left, top, right and bottom.
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub radius: f64,
    pub border: f64,
    pub border_color: Option<u32>,
    pub brightness: f64,
    pub contrast: f64,
    pub saturation: f64,
    pub warmth: f64,
    pub invert: bool,
    /// Shows large pixels as squares.
    pub pixels: bool,
    pub shadow: bool,
    pub shadow_color: Option<u32>,
    pub shadow_opacity: f64,
    pub shadow_blur: f64,
    pub shadow_x: f64,
    pub shadow_y: f64,
    pub opacity: f64,
    pub blend: Blend,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            left: 0.0,
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
            radius: 0.0,
            border: 0.0,
            border_color: None,
            brightness: 0.0,
            contrast: 0.0,
            saturation: 0.0,
            warmth: 0.0,
            invert: false,
            pixels: false,
            shadow: false,
            shadow_color: Some(0),
            shadow_opacity: 35.0,
            shadow_blur: 16.0,
            shadow_x: 0.0,
            shadow_y: 6.0,
            opacity: 100.0,
            blend: Blend::Normal,
        }
    }
}

impl Look {
    pub fn crop(&self) -> [f64; 4] {
        [self.left, self.top, self.right, self.bottom]
    }

    pub fn set_crop(&mut self, crop: [f64; 4]) {
        [self.left, self.top, self.right, self.bottom] = crop;
    }
}

/// A decoded picture. Copies of an object share it.
pub struct Picture {
    pub image: Image,
    /// The file it came from, which is what a saved board keeps.
    pub bytes: Arc<[u8]>,
    /// In points, at its own size.
    pub size: [f64; 2],
    /// What it is made of, if it is a drawing. `image` is a small copy of that.
    pub art: Option<Arc<art::Art>>,
    /// Its average colour, which stands in for it in small previews.
    tone: u32,
}

impl Picture {
    /// `None` until the picture is decoded, and for one that could not be.
    pub fn new(image: Image, bytes: Arc<[u8]>) -> Option<Self> {
        let pixels = image.size()?.map(|v| v as f32);
        let size = image.intrinsic_size().unwrap_or(pixels);
        let last = image.mip_count().checked_sub(1)?;
        let (_, _, rgba) = image.mip_to_rgba(last)?;
        let tone = rgba
            .get(..3)
            .map_or(0x80_8080, |c| u32::from_be_bytes([0, c[0], c[1], c[2]]));
        let art = art::is_art(&bytes).then(|| art::Art::new(bytes.clone()));
        let art = art.flatten().map(Arc::new);
        let size = match &art {
            Some(art) => art.size.map(|v| v * 96.0 / 72.0),
            None => size.map(|v| f64::from(v).max(1.0)),
        };
        Some(Self {
            image,
            bytes,
            size,
            art,
            tone,
        })
    }
}

#[derive(Clone)]
pub struct ImageBody {
    pub picture: Arc<Picture>,
    pub look: Look,
}

pub fn spec() -> ShaderSpec {
    thread_local! {
        static SPEC: OnceCell<ShaderSpec> = const { OnceCell::new() };
    }
    SPEC.with(|spec| {
        spec.get_or_init(|| ShaderSpec::new(include_str!("image.wgsl")))
            .clone()
    })
}

impl ImageBody {
    /// The frame all of the picture would have, given the frame of the part that shows.
    pub fn whole(&self, frame: &Frame) -> Frame {
        let [l, t, r, b] = self.look.crop().map(|v| v / 100.0);
        let size = [
            frame.size[0] / (1.0 - l - r).max(LEAST / 100.0),
            frame.size[1] / (1.0 - t - b).max(LEAST / 100.0),
        ];
        let middle = [(l - r) / 2.0 * size[0], (t - b) / 2.0 * size[1]];
        Frame {
            center: frame.to_world(middle.map(|v| -v)),
            size,
            ..*frame
        }
    }

    /// Crops the picture where it lies, and gives the frame of what is left.
    pub fn crop(&mut self, frame: &Frame, to: [f64; 4]) -> Frame {
        let whole = self.whole(frame);
        let old = self.look.crop();
        let mut crop = to.map(|v| v.clamp(0.0, 100.0 - LEAST));
        for i in 0..4 {
            // The side that moves stops short of the other.
            if to[i] != old[i] {
                crop[i] = crop[i].min(100.0 - LEAST - crop[(i + 2) % 4]).max(0.0);
            }
        }
        self.look.set_crop(crop);
        let [l, t, r, b] = crop.map(|v| v / 100.0);
        Frame {
            center: whole.to_world([(l - r) / 2.0 * whole.size[0], (t - b) / 2.0 * whole.size[1]]),
            size: [whole.size[0] * (1.0 - l - r), whole.size[1] * (1.0 - t - b)],
            ..whole
        }
    }

    pub fn reach(&self) -> f64 {
        let look = &self.look;
        if look.shadow {
            look.shadow_blur * 1.5 + look.shadow_x.abs().max(look.shadow_y.abs()) + 1.0
        } else {
            1.0
        }
    }

    pub fn tone(&self) -> u32 {
        self.picture.tone
    }

    pub fn view(&self, frame: &Frame, view: &View, ink: Color) -> El {
        let look = &self.look;
        let z = view.zoom;
        let size = frame.size.map(|v| (v * z) as f32);
        let [x, y] = view.point(frame.center);
        let [w, h] = size;
        let radius = ((look.radius * z) as f32).min(w.min(h) / 2.0);
        let mut place = el()
            .absolute(x - w / 2.0, y - h / 2.0)
            .size(w, h)
            .rotate(frame.angle as f32)
            .child(self.pixels(size, frame.flip, radius, self.sharp(frame, view)));
        if look.border > 0.0 {
            place = place.child(el().absolute(0.0, 0.0).size(w, h).radius(radius).border(
                (look.border * z) as f32,
                look.border_color.map_or(ink, Color::srgb),
            ));
        }
        if look.shadow {
            place = place.drop_shadow(
                (look.shadow_x * z) as f32,
                (look.shadow_y * z) as f32,
                (look.shadow_blur * z) as f32,
                look.shadow_color
                    .map_or(ink, Color::srgb)
                    .alpha((look.shadow_opacity / 100.0) as f32),
            );
        }
        place
    }

    /// A closer copy of the part of a drawing that is in view, and which part that is.
    fn sharp(&self, frame: &Frame, view: &View) -> Option<art::Tile> {
        let art = self.picture.art.as_ref()?;
        let whole = self.whole(frame);
        let [w, h] = view.size;
        let seen = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]].map(|p| {
            let world = [0, 1].map(|i| (p[i] - view.origin[i]) / view.zoom);
            let own = whole.to_local(world);
            [0, 1].map(|i| own[i] / whole.size[i].max(1e-9) + 0.5)
        });
        let [l, t, r, b] = super::frame::around(seen)?;
        let crop = self.look.crop().map(|v| v / 100.0);
        let shows = [crop[0], crop[1], 1.0 - crop[2], 1.0 - crop[3]];
        let seen = [
            l.max(shows[0]),
            t.max(shows[1]),
            r.min(shows[2]),
            b.min(shows[3]),
        ];
        let base = self.picture.image.size()?;
        art.tile(seen, whole.size.map(|v| v * view.zoom), base)
    }

    /// The part that shows, adjusted, `size` points large.
    fn pixels(&self, size: [f32; 2], flip: [bool; 2], radius: f32, sharp: Option<art::Tile>) -> El {
        let look = &self.look;
        let crop = look.crop().map(|v| (v / 100.0) as f32);
        let mut rect = [0.0; 4];
        for i in 0..2 {
            let (from, to) = (crop[i], crop[i + 2]);
            let full = size[i] / (1.0 - from - to).max(LEAST as f32 / 100.0);
            // The copies beside a picture are its mirror images, so a mirrored one shows a copy.
            rect[i] = if flip[i] {
                size[i] + from * full - 2.0 * full
            } else {
                -from * full
            };
            rect[i + 2] = full;
        }
        let adjust = [look.brightness, look.contrast, look.saturation, look.warmth]
            .map(|v| v as f32 / 100.0);
        // A piece of the picture at a place, of which `rect` has all of `image`.
        let piece = |image: &Image, [x, y, w, h]: [f32; 4], rect: [f32; 4]| {
            let mut shown = el().absolute(x, y).size(w, h).pixels_wrap(
                image.pixels(),
                rect,
                PixelsWrap::Mirror,
            );
            if look.pixels {
                shown = shown.image_filter(ImageFilter::Nearest);
            }
            if adjust != [0.0; 4] || look.invert {
                shown = shown.shader(
                    ElementShader::new(spec())
                        .uniform_vec4(adjust)
                        .uniform_vec4([f32::from(u8::from(look.invert)), 0.0, 0.0, 0.0]),
                );
            }
            shown
        };
        let base = &self.picture.image;
        let [w, h] = size;
        let Some(tile) = sharp else {
            return piece(base, [0.0, 0.0, w, h], rect).radius(radius);
        };
        // The closer copy, and the small one around it.
        let place = |i: usize, at: f64| {
            let full = rect[i + 2];
            let at = at as f32 * full - crop[i] * full;
            if flip[i] { size[i] - at } else { at }
        };
        let (x, u) = (place(0, tile.part[0]), place(0, tile.part[2]));
        let (y, v) = (place(1, tile.part[1]), place(1, tile.part[3]));
        let [l, t, r, b] = [x.min(u), y.min(v), x.max(u), y.max(v)];
        let mirror = |i: usize, long: f32| if flip[i] { -long } else { 0.0 };
        let own = [mirror(0, r - l), mirror(1, b - t), r - l, b - t];
        let (top, low) = (t.clamp(0.0, h), b.clamp(0.0, h));
        let around = [
            [0.0, 0.0, w, top],
            [0.0, low, w, h - low],
            [0.0, top, l, low - top],
            [r, top, w - r, low - top],
        ];
        let around = around.into_iter().filter(|p| p[2] > 0.0 && p[3] > 0.0);
        el().absolute(0.0, 0.0)
            .size(w, h)
            .clip_rounded(radius)
            .children(around.map(|p| {
                let rect = [rect[0] - p[0], rect[1] - p[1], rect[2], rect[3]];
                piece(base, p, rect)
            }))
            .child(piece(&tile.image, [l, t, r - l, b - t], own))
    }

    /// All of the picture, faintly, while it is being cropped.
    pub fn ghost(&self, frame: &Frame, view: &View, ink: Color) -> El {
        let whole = self.whole(frame);
        let mut look = Look {
            shadow: false,
            border: 0.0,
            radius: 0.0,
            ..self.look.clone()
        };
        look.set_crop([0.0; 4]);
        Self {
            picture: self.picture.clone(),
            look,
        }
        .view(&whole, view, ink)
        .layer_opacity(0.35)
    }

    /// Its outline.
    pub fn lines(&self, frame: &Frame) -> Vec<Thread> {
        let [a, b, c, d] = frame.corners();
        vec![
            [a, b, c, d, a]
                .into_iter()
                .map(|[x, y]| [x, y, 0.5])
                .collect(),
        ]
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A picture of 4 by 2 pixels: red, green, blue and white columns.
    pub fn sample() -> Arc<Picture> {
        let row = [
            [255, 0, 0, 255],
            [0, 255, 0, 255],
            [0, 0, 255, 255],
            [255, 255, 255, 255],
        ];
        let bytes: Vec<u8> = row.iter().chain(&row).flatten().copied().collect();
        let image = rune::ImageCache::new(Arc::new(|| {})).rgba(4, 2, bytes);
        image.wait().unwrap();
        Arc::new(Picture::new(image, Arc::new([])).unwrap())
    }

    fn body() -> ImageBody {
        ImageBody {
            picture: sample(),
            look: Look::default(),
        }
    }

    #[test]
    fn cropping_leaves_the_rest_of_the_picture_where_it_was() {
        let mut body = body();
        let mut frame = Frame::around([0.0, 0.0, 200.0, 100.0]);
        frame.angle = 0.4;
        frame.flip = [true, false];
        let whole = body.whole(&frame);
        assert_eq!(whole, frame);
        for crop in [
            [25.0, 0.0, 0.0, 0.0],
            [25.0, 10.0, 25.0, 40.0],
            [0.0, 0.0, 0.0, 0.0],
        ] {
            frame = body.crop(&frame, crop);
            let now = body.whole(&frame);
            for i in 0..2 {
                assert!((now.center[i] - whole.center[i]).abs() < 1e-9);
                assert!((now.size[i] - whole.size[i]).abs() < 1e-9);
            }
        }
        assert!((frame.size[0] - 200.0).abs() < 1e-9);
        // Something always stays.
        frame = body.crop(&frame, [80.0, 0.0, 0.0, 0.0]);
        frame = body.crop(&frame, [80.0, 0.0, 60.0, 0.0]);
        assert_eq!(body.look.crop(), [80.0, 0.0, 18.0, 0.0]);
        assert!((frame.size[0] - 4.0).abs() < 1e-9);
    }
}
