//! Plays samples at any speed and in either direction without changing how high they sound. Short
//! grains of the sound fade into each other. Each begins near where the playing is by now, at the
//! place there that goes on most like the grain before it (WSOLA).

use super::Pcm;
use std::f64::consts::PI;
use std::sync::Arc;

/// Seconds from grain to grain, and how far around its place one is looked for.
const HOP: f64 = 0.020;
const SEARCH: f64 = 0.012;
/// Seconds of silence after the end, so the last of the sound is out before it counts as over.
const TAIL: f64 = 0.15;
/// Samples each second that are enough to compare two places by.
const COMPARED: f64 = 8000.0;

/// A stretch of the sound: the frame it begins at, and which way it is read. Read no way at all, it
/// is silence.
#[derive(Clone, Copy)]
struct Grain {
    from: f64,
    way: f64,
}

pub struct Engine {
    pcm: Arc<Pcm>,
    /// The frame that is heard now.
    at: f64,
    pub speed: f64,
    pub reverse: bool,
    pub looped: bool,
    /// The grain that fades out, and the one that fades in.
    grains: [Grain; 2],
    /// Frames of the output since the last grain began, and how many there are to a grain.
    done: usize,
    hop: usize,
    /// The place was changed from outside, so nothing goes on.
    jumped: bool,
    /// Frames of silence since the end.
    tail: usize,
    over: bool,
}

impl Engine {
    pub fn new(pcm: Arc<Pcm>, share: f64) -> Self {
        let at = share.clamp(0.0, 1.0) * pcm.frames() as f64;
        Self {
            pcm,
            at,
            speed: 1.0,
            reverse: false,
            looped: false,
            grains: [Grain {
                from: 0.0,
                way: 0.0,
            }; 2],
            done: 0,
            hop: 0,
            jumped: true,
            tail: 0,
            over: false,
        }
    }

    /// How much of the sound lies before what is heard now.
    pub fn share(&self) -> f64 {
        (self.at / self.pcm.frames() as f64).clamp(0.0, 1.0)
    }

    pub fn seek(&mut self, share: f64) {
        self.at = share.clamp(0.0, 1.0) * self.pcm.frames() as f64;
        self.jumped = true;
        self.over = false;
        self.tail = 0;
    }

    /// Whether it came to its end.
    pub fn over(&self) -> bool {
        self.over
    }

    fn way(&self) -> f64 {
        if self.reverse { -1.0 } else { 1.0 }
    }

    /// The sound between two frames, and silence beside it.
    fn sample(&self, at: f64) -> [f32; 2] {
        let count = self.pcm.frames() as i64;
        let low = at.floor();
        let part = (at - low) as f32;
        let one = |i: i64| {
            if self.looped {
                self.pcm.frame(i.rem_euclid(count) as usize)
            } else if (0..count).contains(&i) {
                self.pcm.frame(i as usize)
            } else {
                [0.0; 2]
            }
        };
        let a = one(low as i64);
        if part == 0.0 {
            return a;
        }
        let b = one(low as i64 + 1);
        [0, 1].map(|i| a[i] + (b[i] - a[i]) * part)
    }

    /// Where the next grain begins. `step` is how many frames of the sound go to one of the output.
    fn place(&self, step: f64) -> f64 {
        let way = self.way();
        let last = self.grains[1];
        if self.jumped || last.way != way {
            return self.at;
        }
        let rate = f64::from(self.pcm.rate);
        let reach = SEARCH * rate;
        // Where the last grain would go on by itself.
        let mut next = last.from + way * self.hop as f64 * step;
        let count = self.pcm.frames() as f64;
        if self.looped {
            next = self.at + (next - self.at + count / 2.0).rem_euclid(count) - count / 2.0;
        }
        if self.speed == 1.0 && (next - self.at).abs() <= reach {
            return next;
        }
        let stride = (rate / COMPARED).max(1.0).floor();
        let points = (HOP * rate / stride) as usize;
        let mono = |at: f64| {
            let [l, r] = self.sample(at.round());
            l + r
        };
        let read = |from: f64| (0..points).map(move |k| mono(from + way * k as f64 * stride));
        let wanted: Vec<f32> = read(next).collect();
        let like = |from: f64| {
            let (mut both, mut own) = (0.0, 1e-6);
            for (a, b) in read(from).zip(&wanted) {
                both += a * b;
                own += a * a;
            }
            both / own.sqrt()
        };
        // Roughly at first, and then to the frame around the best of those.
        let best = |middle: f64, reach: f64, by: f64| {
            let count = (reach / by) as i64;
            let all = (-count..=count).map(|i| middle + i as f64 * by);
            // In silence every place is as good, and the nearest is the one to take.
            let first = (middle, like(middle));
            all.map(|at| (at, like(at)))
                .fold(first, |a, b| if b.1 > a.1 { b } else { a })
                .0
        };
        let rough = best(self.at, reach, stride);
        best(rough, stride - 1.0, 1.0)
    }

    /// Fills `out`, which has `channels` samples for each frame at `rate`.
    pub fn render(&mut self, out: &mut [f32], rate: u32, channels: usize) {
        let step = f64::from(self.pcm.rate) / f64::from(rate.max(1));
        let hop = ((HOP * f64::from(rate)) as usize).max(1);
        if self.hop != hop {
            (self.hop, self.done) = (hop, hop);
        }
        let count = self.pcm.frames() as f64;
        for frame in out.chunks_exact_mut(channels.max(1)) {
            if self.jumped || self.done >= hop {
                let next = Grain {
                    from: self.place(step),
                    way: self.way(),
                };
                // What was fading in when the place changed goes on from there, fading out.
                let mut last = self.grains[1];
                last.from += last.way * self.done as f64 * step;
                self.grains = [last, next];
                (self.done, self.jumped) = (0, false);
            }
            let t = (self.done as f64 + 0.5) / hop as f64;
            let rise = ((PI / 2.0 * t).sin().powi(2)) as f32;
            let read = |grain: Grain| match grain.way {
                0.0 => [0.0; 2],
                way => self.sample(grain.from + way * self.done as f64 * step),
            };
            let [old, new] = self.grains.map(read);
            let [l, r] = [0, 1].map(|i| old[i] * (1.0 - rise) + new[i] * rise);
            match frame {
                [one] => *one = (l + r) / 2.0,
                [left, right, ..] => (*left, *right) = (l, r),
                [] => {}
            }
            self.done += 1;
            let ended = if self.reverse {
                self.at <= 0.0
            } else {
                self.at >= count
            };
            if ended && !self.looped {
                self.tail += 1;
                self.over = self.tail as f64 > TAIL * f64::from(rate);
                continue;
            }
            self.at += self.way() * self.speed * step;
            if self.looped {
                self.at = self.at.rem_euclid(count);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 16_000;

    /// A second of a tone.
    fn tone(hertz: f64) -> Arc<Pcm> {
        let wave = |i: u32| (f64::from(i) / f64::from(RATE) * hertz * 2.0 * PI).sin() as f32 * 0.5;
        let samples: Vec<f32> = (0..RATE).map(wave).collect();
        Arc::new(Pcm::new(RATE, 1, &samples).unwrap())
    }

    fn played(engine: &mut Engine) -> Vec<f32> {
        let mut all = Vec::new();
        while !engine.over() && all.len() < 10 * RATE as usize {
            let mut out = [0.0; 160];
            engine.render(&mut out, RATE, 1);
            all.extend(out);
        }
        all
    }

    /// How often a tone rises through 0 in each second of its middle.
    fn pitch(all: &[f32]) -> f64 {
        let part = &all[all.len() / 4..all.len() / 2];
        let rises = part.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0);
        rises.count() as f64 * f64::from(RATE) / part.len() as f64
    }

    #[test]
    fn another_speed_takes_another_time_and_sounds_as_high() {
        for (speed, reverse) in [(1.0, false), (0.5, false), (2.0, false), (1.5, true)] {
            let mut engine = Engine::new(tone(220.0), if reverse { 1.0 } else { 0.0 });
            (engine.speed, engine.reverse) = (speed, reverse);
            let all = played(&mut engine);
            let seconds = all.len() as f64 / f64::from(RATE) - TAIL;
            assert!((seconds - 1.0 / speed).abs() < 0.05, "{speed}: {seconds} s");
            let heard = pitch(&all);
            assert!((heard - 220.0).abs() < 12.0, "{speed}: {heard} Hz");
        }
    }

    #[test]
    fn at_its_own_speed_nothing_changes_and_a_loop_never_ends() {
        let pcm = tone(300.0);
        let mut engine = Engine::new(pcm.clone(), 0.0);
        let mut out = vec![0.0; 8000];
        engine.render(&mut out, RATE, 1);
        for i in 1000..8000 {
            assert!((out[i] - pcm.frame(i)[0]).abs() < 1e-3, "frame {i}");
        }
        engine.looped = true;
        let mut long = vec![0.0; 50_000];
        engine.render(&mut long, RATE, 1);
        assert!(!engine.over() && long[49_000..].iter().any(|v| v.abs() > 0.3));
        engine.seek(0.25);
        assert!((engine.share() - 0.25).abs() < 1e-6);
    }
}
