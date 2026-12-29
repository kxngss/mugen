//! Sound on the board: a card with a button, the name, the waveform and the time. The file it came
//! from is kept as it is, and what the settings say only changes how it is played.

use super::blend::Blend;
use super::data::{self, Drawing, Mark, Words, shorten, sketched};
use super::frame::{Frame, View};
use crate::audio::player::Now;
use crate::audio::{MOST_BYTES, MOST_SECONDS, PEAKS, Pcm, clock, player};
use crate::canvas::page_morph::Thread;
use crate::file::Stored;
use crate::file::mugen_format::get;
use crate::object::AlignX;
use rune::rune_json::{Value, json};
use rune::{Color, El, Shape};
use std::f64::consts::TAU;
use std::sync::{Arc, LazyLock};

/// The size of a new one, which everything on it is measured by.
pub const SIZE: [f64; 2] = [340.0, 88.0];

/// How a sound is played and how its card looks. Shares are percentages.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub speed: f64,
    pub reverse: bool,
    pub looped: bool,
    pub volume: f64,
    /// Of the name, the button and the waveform.
    pub color: Option<u32>,
    pub fill: Option<u32>,
    pub fill_opacity: f64,
    pub radius: f64,
    pub opacity: f64,
    pub blend: Blend,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            speed: 1.0,
            reverse: false,
            looped: false,
            volume: 100.0,
            color: None,
            fill: None,
            fill_opacity: 7.0,
            radius: 12.0,
            opacity: 100.0,
            blend: Blend::Normal,
        }
    }
}

/// A file with sound in it. Copies of an object share it.
pub struct Sound {
    pub name: String,
    pub bytes: Arc<[u8]>,
    pub seconds: f64,
    /// How loud its parts are, so its waveform shows without decoding it again.
    peaks: Vec<u8>,
}

impl Sound {
    pub fn new(name: String, bytes: Arc<[u8]>, pcm: &Pcm) -> Self {
        Self {
            name,
            bytes,
            seconds: pcm.seconds(),
            peaks: pcm.peaks(),
        }
    }

    /// What is known of it besides its file.
    pub fn about(&self) -> Value {
        let peaks: Vec<u32> = self.peaks.iter().map(|v| u32::from(*v)).collect();
        json!({ "name": &*self.name, "seconds": self.seconds, "peaks": peaks.store() })
    }

    /// The same again, unless it cannot be true. The file itself is looked at when it is played.
    pub fn of(about: &Value, bytes: Arc<[u8]>) -> Option<Self> {
        let seconds: f64 = get(about, "seconds")?;
        let peaks: Vec<u32> = get(about, "peaks")?;
        let peaks: Option<Vec<u8>> = peaks.into_iter().map(|v| v.try_into().ok()).collect();
        let peaks = peaks.filter(|all| (1..=PEAKS).contains(&all.len()))?;
        let name: String = get(about, "name")?;
        let fits = seconds > 0.0 && seconds <= MOST_SECONDS && bytes.len() <= MOST_BYTES;
        fits.then(|| Self {
            name: name.chars().filter(|c| !c.is_control()).take(200).collect(),
            bytes,
            seconds,
            peaks,
        })
    }
}

/// A made up one with nothing to hear, to show settings on.
pub fn sample() -> Arc<Sound> {
    static SAMPLE: LazyLock<Arc<Sound>> = LazyLock::new(|| {
        let loud = |i: usize| {
            let t = i as f64 / PEAKS as f64;
            let words = (t * 38.0).sin().abs() * (t * 9.0 + 0.6).sin().abs();
            (30.0 + 220.0 * words) as u8
        };
        Arc::new(Sound {
            name: "Recording".into(),
            bytes: Arc::new([]),
            seconds: 95.0,
            peaks: (0..PEAKS).map(loud).collect(),
        })
    });
    SAMPLE.clone()
}

#[derive(Clone)]
pub struct AudioBody {
    pub sound: Arc<Sound>,
    pub look: Look,
}

/// A part of the card that takes a press.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Button,
    /// The waveform, at this share of the sound.
    Wave(f64),
}

/// Where the parts of a card are, in points from its top left corner.
struct Places {
    /// How large everything is, next to a new one.
    unit: f64,
    middle: [f64; 2],
    round: f64,
    /// Left, top, width and height.
    wave: [f64; 4],
}

fn places([w, h]: [f64; 2]) -> Places {
    let unit = (h / SIZE[1]).min(w / (SIZE[0] * 0.55)).max(1e-3);
    let round = 20.0 * unit;
    let left = 16.0 * unit + 2.0 * round + 14.0 * unit;
    let high = 30.0 * unit;
    Places {
        unit,
        middle: [16.0 * unit + round, h / 2.0],
        round,
        wave: [left, (h - high) / 2.0, (w - left - 16.0 * unit).max(1.0), high],
    }
}

impl AudioBody {
    /// Its box and its letters, as those of tables and charts are drawn.
    pub fn chart(&self) -> data::Look {
        let look = &self.look;
        data::Look {
            fill: look.fill,
            fill_opacity: look.fill_opacity,
            radius: look.radius,
            line_width: 0.0,
            ..data::Look::default()
        }
    }

    pub fn reach(&self) -> f64 {
        1.0
    }

    /// Which part of it is at a point of the board. A drag along the waveform may leave it: `held`
    /// tells there is one.
    pub fn part(&self, frame: &Frame, at: [f64; 2], held: bool) -> Option<Part> {
        let still = Frame {
            flip: [false; 2],
            ..*frame
        };
        let p = still.to_local(at);
        let p = [0, 1].map(|i| p[i] + frame.size[i] / 2.0);
        let all = places(frame.size);
        let [x, y, w, h] = all.wave;
        let share = ((p[0] - x) / w).clamp(0.0, 1.0);
        let along = (x..=x + w).contains(&p[0]) && (y..=y + h).contains(&p[1]);
        if held || along {
            return Some(Part::Wave(share));
        }
        let away = (p[0] - all.middle[0]).hypot(p[1] - all.middle[1]);
        (away <= all.round).then_some(Part::Button)
    }

    /// The card with its sound at a place.
    fn draw(&self, size: [f64; 2], ink: Color, now: Now) -> Drawing {
        let look = &self.look;
        let chart = self.chart();
        let ink = look.color.map_or(chart.ink(ink), Color::srgb);
        let Places {
            unit,
            middle: [mx, my],
            round,
            wave: [x, y, w, h],
        } = places(size);
        let mut all = Drawing::default();
        let circle = (0..48).map(|i| {
            let (sin, cos) = (f64::from(i) / 48.0 * TAU).sin_cos();
            [mx + cos * round, my + sin * round]
        });
        all.marks.push(Mark::Area(circle.collect(), ink.alpha(0.12)));
        if now.playing {
            for side in [-1.0, 1.0] {
                let bar = [mx + side * 4.5 * unit - 2.0 * unit, my - 7.0 * unit];
                let rect = [bar[0], bar[1], 4.0 * unit, 14.0 * unit];
                all.marks.push(Mark::Bar(rect, [unit; 4], ink));
            }
        } else {
            // Its weight, not its box, is in the middle.
            let way = if look.reverse { -1.0 } else { 1.0 };
            let sign = [[-5.0, -8.0], [9.0, 0.0], [-5.0, 8.0]];
            let sign = sign.map(|[a, b]| [mx + way * a * unit, my + b * unit]);
            all.marks.push(Mark::Area(sign.to_vec(), ink));
        }
        let gap = 4.0 * unit;
        let count = ((w / gap) as usize).clamp(1, self.sound.peaks.len());
        let each = w / count as f64;
        for i in 0..count {
            let edge = |i: usize| i * self.sound.peaks.len() / count;
            let part = &self.sound.peaks[edge(i)..edge(i + 1)];
            let loud = f64::from(part.iter().copied().max().unwrap_or(0)) / 255.0;
            let (wide, high) = (each * 0.6, (loud * h).max(2.0 * unit));
            let middle = (i as f64 + 0.5) / count as f64;
            let heard = if look.reverse {
                middle >= now.share
            } else {
                middle <= now.share
            };
            let rect = [
                x + i as f64 * each + (each - wide) / 2.0,
                y + (h - high) / 2.0,
                wide,
                high,
            ];
            let color = ink.alpha(if heard { 0.95 } else { 0.32 });
            all.marks.push(Mark::Bar(rect, [wide / 2.0; 4], color));
        }
        let needle = x + now.share * w;
        let line = vec![[needle, y - 2.0 * unit], [needle, y + h + 2.0 * unit]];
        all.marks.push(Mark::Line(line, 1.5 * unit, ink));

        let mut label = chart.label();
        label.size = 11.5 * unit;
        let mut say = |words: String, top: f64, align: AlignX, size: f64, weight: f64, faint: f32| {
            let look = super::text::Look {
                size: size * unit,
                weight,
                align,
                ..label.clone()
            };
            all.words.push(Words {
                words: shorten(&words, &look, w),
                rect: [x, top, w, size * unit * 1.4],
                look,
                ink: ink.alpha(faint),
            });
        };
        let foot = y + h + 5.0 * unit;
        let name = self.sound.name.clone();
        say(name, y - 23.0 * unit, AlignX::Left, 13.0, 600.0, 1.0);
        let at = clock(now.share * self.sound.seconds);
        say(at, foot, AlignX::Left, 11.5, 480.0, 0.7);
        let long = clock(self.sound.seconds);
        say(long, foot, AlignX::Right, 11.5, 480.0, 0.7);
        all
    }

    pub fn view(&self, id: u64, frame: &Frame, view: &View, ink: Color) -> El {
        let drawing = self.draw(frame.size, ink, player::now(id, &self.look));
        self.chart().show(&drawing, 0.0, frame, view, ink)
    }

    /// The card as it is before anything is played, for files and pictures.
    pub fn still(&self, size: [f64; 2], ink: Color) -> Drawing {
        let now = Now {
            share: 0.0,
            playing: false,
        };
        self.draw(size, ink, now)
    }

    pub fn sketch(
        &self,
        shape: Shape,
        frame: &Frame,
        origin: [f64; 2],
        zoom: f64,
        ink: Color,
    ) -> Shape {
        sketched(self.still(frame.size, ink), shape, frame, origin, zoom)
    }

    /// Its outline.
    pub fn lines(&self, frame: &Frame) -> Vec<Thread> {
        let [a, b, c, d] = frame.corners().map(|[x, y]| [x, y, 0.5]);
        vec![vec![a, b, c, d, a]]
    }

    /// All of it, if its name says `folded`.
    pub fn found(&self, size: [f64; 2], folded: &[char]) -> Vec<Vec<[f64; 4]>> {
        if super::text::places(&self.sound.name, folded).is_empty() {
            return Vec::new();
        }
        vec![vec![[0.0, 0.0, size[0], size[1]]]]
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn sample() -> AudioBody {
        let wave: Vec<f32> = (0..8000).map(|i| (i as f32 * 0.1).sin()).collect();
        let pcm = Pcm::new(8000, 1, &wave).unwrap();
        AudioBody {
            sound: Arc::new(Sound::new("Memo.wav".into(), Arc::new([1, 2, 3]), &pcm)),
            look: Look::default(),
        }
    }

    #[test]
    fn a_press_finds_the_button_and_the_place_in_the_waveform() {
        let body = sample();
        let mut frame = Frame::around([100.0, 100.0, 100.0 + SIZE[0], 100.0 + SIZE[1]]);
        assert_eq!(body.part(&frame, [136.0, 144.0], false), Some(Part::Button));
        let [x, y, w, h] = places(SIZE).wave;
        let at = |share: f64| [100.0 + x + share * w, 100.0 + y + h / 2.0];
        let Some(Part::Wave(share)) = body.part(&frame, at(0.25), false) else {
            panic!("the waveform");
        };
        assert!((share - 0.25).abs() < 1e-9);
        // The rest of the card moves it, unless a drag began on the waveform.
        let corner = [103.0, 103.0];
        assert_eq!(body.part(&frame, corner, false), None);
        assert_eq!(body.part(&frame, corner, true), Some(Part::Wave(0.0)));
        // It turns with its card.
        frame.angle = std::f64::consts::PI;
        let far = [100.0 + SIZE[0] - 36.0, 144.0];
        assert_eq!(body.part(&frame, far, false), Some(Part::Button));
    }

    #[test]
    fn what_is_known_of_a_sound_comes_back_unless_it_cannot_be() {
        let sound = sample().sound;
        let back = Sound::of(&sound.about(), sound.bytes.clone()).unwrap();
        assert_eq!((&back.name, back.seconds), (&sound.name, sound.seconds));
        assert_eq!(back.peaks, sound.peaks);
        for bad in [
            json!({ "name": "a", "seconds": -1.0, "peaks": [1] }),
            json!({ "name": "a", "seconds": 1.0, "peaks": [] }),
            json!({ "name": "a", "seconds": 1.0, "peaks": [256] }),
        ] {
            assert!(Sound::of(&bad, sound.bytes.clone()).is_none());
        }
    }
}
