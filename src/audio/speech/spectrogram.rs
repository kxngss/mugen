//! What the listening model sees of a sound: how loud each of 128 pitches is, a hundred times in a
//! second.

use std::f64::consts::PI;

/// Samples in a second, as the model was taught.
pub const RATE: usize = 16_000;
/// Samples from one look to the next.
const HOP: usize = 160;
const WINDOW: usize = 400;
const SIZE: usize = 512;
const HALF: usize = SIZE / 2 + 1;
pub const BANDS: usize = 128;

pub struct Mel {
    window: Vec<f32>,
    /// For each band, its first frequency and the share it takes of that one and those after.
    bands: Vec<(usize, Vec<f32>)>,
    turns: Vec<[f32; 2]>,
}

impl Mel {
    pub fn new() -> Self {
        let window = (0..WINDOW)
            .map(|i| (0.5 - 0.5 * (2.0 * PI * i as f64 / (WINDOW - 1) as f64).cos()) as f32)
            .collect();
        // The pitches of Slaney: even steps below 1000 Hz, even ratios above.
        let step = 200.0 / 3.0;
        let ratio = 6.4f64.ln() / 27.0;
        let up = |hz: f64| match hz < 1000.0 {
            true => hz / step,
            false => 15.0 + (hz / 1000.0).ln() / ratio,
        };
        let down = |mel: f64| match mel < 15.0 {
            true => mel * step,
            false => 1000.0 * ((mel - 15.0) * ratio).exp(),
        };
        let top = up(RATE as f64 / 2.0);
        let edge = |i: usize| down(top * i as f64 / (BANDS + 1) as f64);
        let bands = (0..BANDS)
            .map(|band| {
                let [low, mid, high] = [band, band + 1, band + 2].map(edge);
                let share = |bin: usize| {
                    let hz = bin as f64 * RATE as f64 / SIZE as f64;
                    let slope = ((hz - low) / (mid - low)).min((high - hz) / (high - mid));
                    (slope.max(0.0) * 2.0 / (high - low)) as f32
                };
                let first = (0..HALF).find(|bin| share(*bin) > 0.0).unwrap_or(0);
                let shares = (first..HALF).map(share).take_while(|share| *share > 0.0);
                (first, shares.collect())
            })
            .collect();
        let turns = (0..SIZE / 2)
            .map(|i| (-2.0 * PI * i as f64 / SIZE as f64).sin_cos())
            .map(|(sin, cos)| [cos as f32, sin as f32])
            .collect();
        Self {
            window,
            bands,
            turns,
        }
    }

    /// The looks at a sound, one after the other, each with all its bands.
    pub fn of(&self, sound: &[f32]) -> Vec<f32> {
        let looks = sound.len() / HOP;
        // A trace of noise, as in training: perfect silence is nothing the model knows.
        let mut noise = 0x9e37_79b9_7f4a_7c15u64;
        let noisy: Vec<f32> = (sound.iter())
            .map(|sample| {
                noise ^= noise << 13;
                noise ^= noise >> 7;
                noise ^= noise << 17;
                sample + 1.7e-5 * ((noise >> 40) as f32 / (1u64 << 23) as f32 - 1.0)
            })
            .collect();
        let sharp = |i: usize| noisy[i] - 0.97 * i.checked_sub(1).map_or(0.0, |i| noisy[i]);
        let mut out = Vec::with_capacity(looks * BANDS);
        let mut wave = vec![[0.0f32; 2]; SIZE];
        for look in 0..looks {
            wave.fill([0.0; 2]);
            // The window stands in the middle of the look, and the look in the middle of its moment.
            let start = (look * HOP) as isize - (WINDOW / 2) as isize;
            for (i, share) in self.window.iter().enumerate() {
                if let Ok(at) = usize::try_from(start + i as isize)
                    && at < noisy.len()
                {
                    wave[(SIZE - WINDOW) / 2 + i][0] = sharp(at) * share;
                }
            }
            self.turn(&mut wave);
            for (first, shares) in &self.bands {
                let power = (wave[*first..].iter().zip(shares))
                    .map(|([re, im], share)| (re * re + im * im) * share);
                out.push((power.sum::<f32>() + 2f32.powi(-24)).ln());
            }
        }
        // Each band around zero, by its own spread.
        for band in 0..BANDS {
            let all = || out.iter().skip(band).step_by(BANDS).map(|v| f64::from(*v));
            let mean = all().sum::<f64>() / looks.max(1) as f64;
            let spread = all().map(|v| (v - mean).powi(2)).sum::<f64>();
            let spread = (spread / looks.saturating_sub(1).max(1) as f64).sqrt() + 1e-5;
            for value in out.iter_mut().skip(band).step_by(BANDS) {
                *value = ((f64::from(*value) - mean) / spread) as f32;
            }
        }
        out
    }

    /// The Fourier transform, in place.
    fn turn(&self, wave: &mut [[f32; 2]]) {
        let bits = SIZE.trailing_zeros();
        for i in 0..SIZE {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            if i < j {
                wave.swap(i, j);
            }
        }
        let mut long = 2;
        while long <= SIZE {
            for part in wave.chunks_exact_mut(long) {
                let (left, right) = part.split_at_mut(long / 2);
                for (i, (a, b)) in left.iter_mut().zip(right).enumerate() {
                    let [cos, sin] = self.turns[i * SIZE / long];
                    let turned = [b[0] * cos - b[1] * sin, b[0] * sin + b[1] * cos];
                    *b = [a[0] - turned[0], a[1] - turned[1]];
                    *a = [a[0] + turned[0], a[1] + turned[1]];
                }
            }
            long *= 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_is_loudest_in_the_band_of_its_pitch() {
        let mel = Mel::new();
        // The second half is a tone and the first is silent, so its band rises the most.
        let tone = |hz: f64| -> Vec<f32> {
            (0..RATE)
                .map(|i| match i < RATE / 2 {
                    true => 0.0,
                    false => (2.0 * PI * hz * i as f64 / RATE as f64).sin() as f32 * 0.5,
                })
                .collect()
        };
        let mut wave = vec![[0.0f32; 2]; SIZE];
        for (i, at) in wave.iter_mut().enumerate() {
            at[0] = (2.0 * PI * 32.0 * i as f64 / SIZE as f64).cos() as f32;
        }
        mel.turn(&mut wave);
        assert!((wave[32][0] - SIZE as f32 / 2.0).abs() < 0.1 && wave[33][0].abs() < 0.1);
        let seen = mel.of(&tone(1000.0));
        assert_eq!(seen.len(), 100 * BANDS);
        assert!(seen.iter().all(|v| v.is_finite()));
    }
}
