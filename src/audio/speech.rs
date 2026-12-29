//! Turns speech into text and text into speech, on this computer. Each model is downloaded when the
//! user asks for it, and is in memory only while it works. Nothing that is said or written leaves
//! the computer.

pub mod read_aloud;
mod spectrogram;
pub mod transcribe;

use crate::app::model_download::{Model, Part};
use crate::audio::{MOST_BYTES, Pcm, decode, wav};
use crate::file::progress::{self, Doing};
use crate::file::{Coming, apart};
use crate::object::audio::Sound;
use rten::{RunOptions, ThreadPool};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Cohere Transcribe 2 by Cohere, Apache License 2.0, made smaller by the ONNX community.
const NANO: &str = "https://huggingface.co/onnx-community/cohere-transcribe-2.0-nano-ONNX/resolve/772ddbc4c50b683b944afd58dc48e1bbc9040797/onnx/";
const NANO_WORDS: &str = "https://huggingface.co/onnx-community/cohere-transcribe-2.0-nano-ONNX/resolve/772ddbc4c50b683b944afd58dc48e1bbc9040797/";
const LARGE: &str = "https://huggingface.co/onnx-community/cohere-transcribe-2.0-ONNX/resolve/03597dd031704c6ca168d70cfe7026176dd952b5/onnx/";
const LARGE_WORDS: &str = "https://huggingface.co/onnx-community/cohere-transcribe-2.0-ONNX/resolve/03597dd031704c6ca168d70cfe7026176dd952b5/";
/// Supertonic 3 by Supertone, under its OpenRAIL-M license.
const VOICE: &str = "https://huggingface.co/Supertone/supertonic-3/resolve/3cadd1ee6394adea1bd021217a0e650ede09a323/onnx/";
const STYLES: &str = "https://huggingface.co/Supertone/supertonic-3/resolve/3cadd1ee6394adea1bd021217a0e650ede09a323/voice_styles/";

const fn part(from: &'static str, name: &'static str, size: u64, sum: &'static str) -> Part {
    Part {
        from,
        name,
        size,
        sum,
    }
}

const WORDS_SUM: &str = "e1d0e811976d86979b8d4320d26b52c626b45588b1d9bb39846613bdb054fee5";

static MODELS: [Model; 3] = [
    Model::new(
        ["speech", "cohere transcribe 2 nano"],
        &[
            part(
                NANO,
                transcribe::ENCODER,
                1_393_159,
                "2ba39f89770b172014a910b8e4f13fc628ed9f054121652abb12ef208b48c798",
            ),
            part(
                NANO,
                "encoder_model_q4f16.onnx_data",
                290_239_210,
                "1b842e5a9edefae5767f213df14843905eb82339597979017364449dfe1120a9",
            ),
            part(
                NANO,
                transcribe::DECODER,
                306_852,
                "c11232d0faf9643a03a08d9626ca32458f9ffea1553b5df05d946b89d356e4ad",
            ),
            part(
                NANO,
                "decoder_model_merged_q4f16.onnx_data",
                80_740_352,
                "474b1beb46251fb40f73445571130406609401a7573e04d6bbffb96778e30040",
            ),
            part(NANO_WORDS, transcribe::WORDS, 1_816_684, WORDS_SUM),
        ],
    ),
    Model::new(
        ["speech", "cohere transcribe 2"],
        &[
            part(
                LARGE,
                transcribe::ENCODER,
                3_301_187,
                "2a0e972336883731f0caab78be198de2b63b7ddb54dba9b17bf23024ddd4e418",
            ),
            part(
                LARGE,
                "encoder_model_q4f16.onnx_data",
                1_073_306_346,
                "437bacdd3352dca85ccd84d16e767fda236d92aa23f9688eae7cad3f2ee9c28b",
            ),
            part(
                LARGE,
                "encoder_model_q4f16.onnx_data_1",
                421_171_200,
                "a00ed04a556a708989e4c345e0f7288605c4e0a33db6516b3b0f63540bab7dca",
            ),
            part(
                LARGE,
                transcribe::DECODER,
                600_311,
                "f5cbb1489368998fccfa248463c4dc52b2aa80c382e71ef72336f3b8619ca3d5",
            ),
            part(
                LARGE,
                "decoder_model_merged_q4f16.onnx_data",
                118_489_088,
                "68ae51c928a3415fb040ad97690f2aa3d6956e4be93607aee53fdd6887adc0e0",
            ),
            part(LARGE_WORDS, transcribe::WORDS, 1_816_684, WORDS_SUM),
        ],
    ),
    Model::new(
        ["speech", "supertonic 3"],
        &[
            part(
                VOICE,
                "duration_predictor.onnx",
                3_700_147,
                "c3eb91414d5ff8a7a239b7fe9e34e7e2bf8a8140d8375ffb14718b1c639325db",
            ),
            part(
                VOICE,
                "text_encoder.onnx",
                36_416_150,
                "c7befd5ea8c3119769e8a6c1486c4edc6a3bc8365c67621c881bbb774b9902ff",
            ),
            part(
                VOICE,
                "vector_estimator.onnx",
                256_534_781,
                "883ac868ea0275ef0e991524dc64f16b3c0376efd7c320af6b53f5b780d7c61c",
            ),
            part(
                VOICE,
                "vocoder.onnx",
                101_424_195,
                "085de76dd8e8d5836d6ca66826601f615939218f90e519f70ee8a36ed2a4c4ba",
            ),
            part(
                VOICE,
                "unicode_indexer.json",
                277_676,
                "9bf7346e43883a81f8645c81224f786d43c5b57f3641f6e7671a7d6c493cb24f",
            ),
            part(
                STYLES,
                "F1.json",
                292_046,
                "bbdec6ee00231c2c742ad05483df5334cab3b52fda3ba38e6a07059c4563dbc2",
            ),
            part(
                STYLES,
                "F2.json",
                292_423,
                "7c722c6a72707b1a77f035d67f0d1351ba187738e06f7683e8c72b1df3477fc6",
            ),
            part(
                STYLES,
                "F3.json",
                290_794,
                "12f6ef2573baa2defa1128069cb59f203e3ab67c92af77b42df8a0e3a2f7c6ab",
            ),
            part(
                STYLES,
                "F4.json",
                291_808,
                "c2fa764c1225a76dfc3e2c73e8aa4f70d9ee48793860eb34c295fff01c2e032b",
            ),
            part(
                STYLES,
                "F5.json",
                291_479,
                "45966e73316415626cf41a7d1c6f3b4c70dbc1ba2bee5c1978ef0ce33244fc8d",
            ),
            part(
                STYLES,
                "M1.json",
                291_748,
                "e35604687f5d23694b8e91593a93eec0e4eca6c0b02bb8ed69139ab2ea6b0a5b",
            ),
            part(
                STYLES,
                "M2.json",
                292_055,
                "b76cbf62bac707c710cf0ae5aba5e31eea1a6339a9734bfae33ab98499534a50",
            ),
            part(
                STYLES,
                "M3.json",
                290_198,
                "ea1ac35ccb91b0d7ecad533a2fbd0eec10c91513d8951e3b25fbba99954e159b",
            ),
            part(
                STYLES,
                "M4.json",
                291_522,
                "ca8eefad4fcd989c9379032ff3e50738adc547eeb5e221b82593a6d7b3bac303",
            ),
            part(
                STYLES,
                "M5.json",
                291_469,
                "dd22b92740314321f8ae11c5e87f8dd60d060f15dd3a632b5adf77f471f77af2",
            ),
        ],
    ),
];

/// The models there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Nano,
    Large,
    Voice,
}

impl Which {
    #[cfg(test)]
    pub const ALL: [Self; 3] = [Self::Nano, Self::Large, Self::Voice];
    /// Those that listen, in the order the settings offer them.
    pub const HEAR: [Self; 2] = [Self::Nano, Self::Large];

    pub fn model(self) -> &'static Model {
        &MODELS[self as usize]
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Nano => "Cohere Transcribe 2 Nano",
            Self::Large => "Cohere Transcribe 2",
            Self::Voice => "Supertonic 3",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Nano => "speech-nano",
            Self::Large => "speech-large",
            Self::Voice => "speech-voice",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::Nano => tr!("speech.fast_and_right_about_most_recordings"),
            Self::Large => tr!("speech.fewer_mistakes_but_several_times_slower_and"),
            Self::Voice => {
                tr!("speech.ten_voices_its_license_asks_you_to")
            }
        }
    }

    /// The languages it knows and the license it comes under.
    pub fn facts(self) -> [&'static str; 2] {
        match self {
            Self::Nano | Self::Large => [tr!("speech.14_languages"), "Apache 2.0"],
            Self::Voice => [tr!("speech.31_languages"), "OpenRAIL-M"],
        }
    }
}

/// How the models run. The other half of the processor keeps the board smooth.
fn options() -> RunOptions {
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get() / 2);
    let pool = ThreadPool::with_num_threads(threads.clamp(1, 8));
    RunOptions::default().with_thread_pool(Some(Arc::new(pool)))
}

/// What came of a job. Nothing if it was stopped.
pub type Answer<T> = Result<Option<T>, String>;

/// Writes down what is said in the file of a sound. Empty if nobody speaks.
pub fn write(
    sound: Arc<Sound>,
    which: Which,
    how: transcribe::How,
    stop: Arc<AtomicBool>,
) -> Coming<Answer<String>> {
    apart(move || {
        progress::tell(Doing::Sounds, 0, 1);
        let pcm = decode(&sound.bytes).map_err(|why| why.about(&sound.name))?;
        let samples = plain(&pcm);
        drop(pcm);
        if stop.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let all = samples.len() / spectrogram::RATE;
        progress::tell(Doing::Listening, 0, all);
        let ears = which
            .model()
            .open(|folder| transcribe::Ears::open(folder, options()))?;
        let tell = |at: usize| progress::tell(Doing::Listening, at / spectrogram::RATE, all);
        ears.listen(&samples, how, &stop, &tell)
    })
}

/// Reads a text aloud, into a sound called `name`. Nothing if it was stopped.
pub fn read(
    text: String,
    name: String,
    how: read_aloud::How,
    stop: Arc<AtomicBool>,
) -> Coming<Answer<Arc<Sound>>> {
    apart(move || {
        progress::tell(Doing::Speaking, 0, 0);
        let (voice, folder) = (Which::Voice.model())
            .open(|folder| Ok((read_aloud::Voice::open(folder, options())?, folder.to_owned())))?;
        let tell = |at, all| progress::tell(Doing::Speaking, at, all);
        let said = voice.say(&folder, &text, how, &stop, &tell)?;
        let Some(mut said) = said else {
            return Ok(None);
        };
        // The voices are quiet next to what else is on a board.
        let loud = said.iter().fold(0.0f32, |most, v| most.max(v.abs()));
        let more = (0.8 / loud.max(1e-3)).clamp(1.0, 4.0);
        said.iter_mut().for_each(|v| *v *= more);
        let pcm =
            Pcm::new(read_aloud::RATE, 1, &said).ok_or(tr!("speech.there_is_nothing_in_it_to_read"))?;
        let bytes = wav(pcm.rate, &pcm.data);
        if bytes.len() > MOST_BYTES {
            return Err(tr!("speech.it_is_too_long_for_one_sound").into());
        }
        Ok(Some(Arc::new(Sound::new(name, bytes.into(), &pcm))))
    })
}

/// The samples of a sound the way the models hear: one channel, 16000 in a second.
fn plain(pcm: &Pcm) -> Vec<f32> {
    use std::f64::consts::PI;
    let both = |a: u32, b: u32| {
        let (mut a, mut b) = (a, b);
        while b > 0 {
            (a, b) = (b, a % b);
        }
        a
    };
    let to = spectrogram::RATE as u32;
    let shared = both(pcm.rate, to);
    let (up, down) = ((to / shared) as usize, (pcm.rate / shared) as usize);
    let mono = |i: usize| pcm.frame(i).iter().sum::<f32>() * 0.5;
    if up == down {
        return (0..pcm.frames()).map(mono).collect();
    }
    // What is too high for the new rate would come back as noise, so it is left out.
    let cut = (up as f64 / down as f64).min(1.0) * 0.94;
    let half = (16.0 / cut).ceil() as isize;
    // The shares of the samples around a new one, for every place it can have between two.
    let rows: Vec<Vec<f32>> = (0..up)
        .map(|place| {
            let share = |i: isize| {
                let x = i as f64 - place as f64 / up as f64;
                let wave = if x.abs() < 1e-9 {
                    1.0
                } else {
                    (PI * cut * x).sin() / (PI * cut * x)
                };
                let near = 0.5 + 0.5 * (PI * x / (half + 1) as f64).cos();
                (cut * wave * near) as f32
            };
            (1 - half..=half).map(share).collect()
        })
        .collect();
    (0..pcm.frames() * up / down)
        .map(|i| {
            let first = (i * down / up) as isize + 1 - half;
            (rows[i * down % up].iter().zip(first..))
                .filter(|(_, at)| (0..pcm.frames() as isize).contains(at))
                .map(|(share, at)| share * mono(at as usize))
                .sum()
        })
        .collect()
}

/// How many words at the end only say again what was written before them, if a model goes in
/// circles.
fn circles(words: &[usize]) -> Option<usize> {
    (1..=8).find_map(|long: usize| {
        let times = 12usize.div_ceil(long).max(4);
        let more = long * (times - 1);
        let same = words.len() >= long * times
            && (words.iter().rev())
                .zip(words.iter().rev().skip(long))
                .take(more)
                .all(|(a, b)| a == b);
        same.then_some(more)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_keeps_its_pitch_and_loses_what_is_too_high() {
        let tone = |rate: u32, hz: f64| {
            let wave = |i: u32| (std::f64::consts::TAU * hz * f64::from(i) / f64::from(rate)).sin();
            let samples: Vec<f32> = (0..rate).map(|i| wave(i) as f32 * 0.5).collect();
            plain(&Pcm::new(rate, 1, &samples).unwrap())
        };
        for rate in [44_100, 48_000, 22_050, 8_000] {
            let heard = tone(rate, 440.0);
            assert_eq!(heard.len(), 16_000);
            // A wave of 440 Hz crosses zero 440 times on its way up.
            let ups = heard.windows(2).filter(|two| two[0] < 0.0 && two[1] >= 0.0);
            assert!((439..=441).contains(&ups.count()), "{rate}");
            let most = heard[1000..15_000].iter().fold(0.0f32, |m, v| m.max(*v));
            assert!((most - 0.5).abs() < 0.02, "{rate} {most}");
        }
        let gone = tone(48_000, 12_000.0);
        assert!(gone[1000..15_000].iter().all(|v| v.abs() < 0.01));
    }

    #[test]
    fn going_in_circles_is_noticed_and_cut_to_one_round() {
        assert_eq!(circles(&[7; 12]), Some(11));
        assert_eq!(circles(&[7; 11]), None);
        let words: Vec<usize> = [1, 2].into_iter().chain([5, 6].repeat(6)).collect();
        assert_eq!(circles(&words), Some(10));
    }

    #[test]
    fn every_model_is_whole_and_apart_from_the_others() {
        for which in Which::ALL {
            assert!(which.model().size() > 300_000_000, "{}", which.name());
            assert!(!which.model().here());
        }
    }
}
