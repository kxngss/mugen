//! Sound as samples: what files are decoded into, how long they may be, and what shows of them.
//! `stretch` plays samples at another speed in the same pitch, and `player` is what is heard.

pub mod app_sounds;
pub mod player;
pub mod speech;
pub mod stretch;

use rune::{AudioClip, AudioClipError};
use rune_audio::{AudioError, DecodeLimits, DecodeOptions};

/// What files with sound end in.
pub const TYPES: [&str; 6] = ["mp3", "wav", "m4a", "aac", "flac", "ogg"];
/// The largest file, which goes into the board as it is and over a connection in one piece.
pub const MOST_BYTES: usize = 200 << 20;
/// The longest sound, in seconds.
pub const MOST_SECONDS: f64 = 2.0 * 3600.0;
/// Memory for a sound while it is decoded: two hours of one channel at 48 kHz, or one of two.
// shortcut: all of a sound is decoded at once, decode it piece by piece if longer ones are asked for.
const MOST_MEMORY: usize = 1_400_000_000;
/// How many bars of a waveform are kept, which is as many as ever show.
pub const PEAKS: usize = 1000;

/// Why a file is not on the board, or is not heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Gone,
    Damaged,
    Unsupported,
    Long,
    Large,
}

impl Refused {
    /// What to say about a file called `name`.
    pub fn about(self, name: &str) -> String {
        match self {
            Self::Gone => tr!("audio.name_could_not_be_read", name = name),
            Self::Damaged => tr!("audio.name_is_damaged_or_holds_no_sound", name = name),
            Self::Unsupported => tr!("audio.name_has_a_kind_of_sound_mugen", name = name),
            Self::Long => {
                tr!("audio.name_is_too_long_up_to_2", name = name)
            }
            Self::Large => tr!("audio.name_is_too_large_up_to_200", name = name),
        }
    }
}

/// Decoded sound of one channel or two.
pub struct Pcm {
    pub rate: u32,
    pub channels: usize,
    pub data: Vec<i16>,
}

impl Pcm {
    /// From samples between -1 and 1. More than two channels become one.
    pub fn new(rate: u32, channels: usize, samples: &[f32]) -> Option<Self> {
        if rate == 0 || channels == 0 || samples.len() < channels {
            return None;
        }
        let whole = |v: f32| (v.clamp(-1.0, 1.0) * 32767.0) as i16;
        let all = samples.chunks_exact(channels);
        let (channels, data) = if channels > 2 {
            let mixed = all.map(|frame| whole(frame.iter().sum::<f32>() / channels as f32));
            (1, mixed.collect())
        } else {
            (channels, all.flatten().map(|v| whole(*v)).collect())
        };
        Some(Self {
            rate,
            channels,
            data,
        })
    }

    pub fn frames(&self) -> usize {
        self.data.len() / self.channels
    }

    pub fn seconds(&self) -> f64 {
        self.frames() as f64 / f64::from(self.rate)
    }

    /// The left and right of a frame, between -1 and 1.
    pub fn frame(&self, i: usize) -> [f32; 2] {
        let at = i * self.channels;
        [at, at + self.channels - 1].map(|i| f32::from(self.data[i]) / 32768.0)
    }

    /// How loud each part of it gets, the loudest being 255.
    pub fn peaks(&self) -> Vec<u8> {
        let count = PEAKS.min(self.frames());
        let edge = |i: usize| i * self.frames() / count * self.channels;
        let loud = (0..count).map(|i| {
            let part = &self.data[edge(i)..edge(i + 1)];
            part.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0)
        });
        let loud: Vec<u16> = loud.collect();
        let most = f32::from(loud.iter().copied().max().unwrap_or(0).max(1));
        let share = |v: u16| (f32::from(v) / most * 255.0) as u8;
        loud.into_iter().map(share).collect()
    }
}

/// Decodes a file. Takes seconds for a long one, so it is for a thread.
pub fn decode(bytes: &[u8]) -> Result<Pcm, Refused> {
    if bytes.len() > MOST_BYTES {
        return Err(Refused::Large);
    }
    let options = DecodeOptions {
        limits: DecodeLimits {
            max_frames: u64::MAX,
            max_bytes: MOST_MEMORY,
            ..DecodeLimits::default()
        },
        apply_trim: true,
        skip_corrupt_packets: true,
    };
    let pcm = match rune_audio::decode_with_options(bytes, &options) {
        Ok(all) => Pcm::new(
            all.audio.sample_rate(),
            all.audio.channels().into(),
            all.audio.samples(),
        ),
        // What Windows knows and Rune does not, such as Apple's lossless sound.
        Err(AudioError::UnsupportedFormat) => {
            let clip = AudioClip::decode(bytes.to_vec()).map_err(|error| match error {
                AudioClipError::TooLarge(_) => Refused::Long,
                _ => Refused::Unsupported,
            })?;
            Pcm::new(clip.sample_rate(), clip.channels().into(), clip.samples())
        }
        Err(
            AudioError::FramesExceeded { .. }
            | AudioError::MemoryLimitExceeded { .. }
            | AudioError::OutOfMemory,
        ) => return Err(Refused::Long),
        Err(_) => return Err(Refused::Damaged),
    };
    let pcm = pcm.ok_or(Refused::Damaged)?;
    if pcm.seconds() > MOST_SECONDS {
        return Err(Refused::Long);
    }
    Ok(pcm)
}

/// A WAV file of one channel.
pub fn wav(rate: u32, samples: &[i16]) -> Vec<u8> {
    let size = samples.len() as u32 * 2;
    let mut all = Vec::with_capacity(44 + samples.len() * 2);
    all.extend(b"RIFF");
    all.extend((36 + size).to_le_bytes());
    all.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    all.extend(rate.to_le_bytes());
    all.extend((rate * 2).to_le_bytes());
    all.extend(b"\x02\0\x10\0data");
    all.extend(size.to_le_bytes());
    all.extend(samples.iter().flat_map(|v| v.to_le_bytes()));
    all
}

/// Seconds as a clock shows them.
pub fn clock(seconds: f64) -> String {
    let all = seconds.max(0.0) as u64;
    let (h, m, s) = (all / 3600, all / 60 % 60, all % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_becomes_samples_and_bars_or_a_reason() {
        let mut samples = vec![0; 4000];
        samples.extend([16000; 4000]);
        let pcm = decode(&wav(8000, &samples)).unwrap();
        assert_eq!((pcm.rate, pcm.frames(), pcm.seconds()), (8000, 8000, 1.0));
        let peaks = pcm.peaks();
        assert_eq!((peaks.len(), peaks[0], peaks[PEAKS - 1]), (PEAKS, 0, 255));
        assert_eq!(decode(&wav(8000, &[])).err(), Some(Refused::Damaged));
        assert!(decode(b"no sound at all").is_err());
        assert_eq!(clock(3725.9), "1:02:05");
    }
}
