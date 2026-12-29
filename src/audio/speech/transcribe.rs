//! Runs Cohere Transcribe 2, which listens to half a minute at a time and then writes down what was
//! said word by word.

use super::spectrogram::{BANDS, Mel, RATE};
use rten::{Model, NodeId, RunOptions, Value, ValueOrView};
use rten_tensor::prelude::*;
use rten_tensor::{NdTensor, NdTensorView, Tensor};
use std::ops::Range;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// The files, in the order `Ears::open` takes them.
pub const ENCODER: &str = "encoder_model_q4f16.onnx";
pub const DECODER: &str = "decoder_model_merged_q4f16.onnx";
pub const WORDS: &str = "tokenizer.json";

/// The numbers of the languages it knows among its words.
const TONGUES: [i32; 14] = [28, 50, 60, 62, 69, 76, 77, 97, 98, 110, 148, 149, 169, 194];
/// What they are called in the settings, after the choice to find it out.
pub const NAMES: [&str; 15] = [
    "Automatic",
    "Arabic",
    "Chinese",
    "Dutch",
    "English",
    "French",
    "German",
    "Greek",
    "Italian",
    "Japanese",
    "Korean",
    "Polish",
    "Portuguese",
    "Spanish",
    "Vietnamese",
];
/// What stands for a language it is to find out itself.
const ANY: i32 = 21;
const VERBATIM: i32 = 221;
const CLEAN: i32 = 222;
const END: usize = 3;
/// Words up to here are signs with a meaning of their own.
const SIGNS: usize = 255;

/// The most it hears at once.
const PIECE: usize = 35 * RATE;
/// Where in the end of a piece a quiet place is looked for.
const SEARCH: usize = 12 * RATE;
/// The length of a quiet place.
const QUIET: usize = RATE * 3 / 10;
/// A piece shorter than this is not cut again.
const SHORT: usize = 4 * RATE;
/// The most words of one piece.
const LONGEST: usize = 500;
/// Loudest sample of what counts as silence, about -60 dB.
const SILENT: f32 = 0.001;

/// How something is to be written down.
#[derive(Clone, Copy, Default)]
pub struct How {
    /// Its number in `TONGUES`, or nothing to find it out.
    pub tongue: Option<usize>,
    /// Leaves out "uhm" and words said twice.
    pub clean: bool,
}

pub struct Ears {
    encoder: Model,
    decoder: Model,
    options: RunOptions,
    mel: Mel,
    /// What it remembers of each layer: the name it is handed in by and the one it comes back by.
    past: Vec<[NodeId; 2]>,
    /// The words so far, the sound as the encoder heard it, and the marks it gives every word.
    ends: [NodeId; 3],
    words: Vec<Vec<u8>>,
}

impl Ears {
    pub fn open(folder: &Path, options: RunOptions) -> Result<Self, String> {
        let load = |name: &str| Model::load_file(folder.join(name)).map_err(|e| e.to_string());
        let words = std::fs::read(folder.join(WORDS)).map_err(|e| e.to_string())?;
        let words = vocabulary(&words).ok_or(tr!("speech.hear.its_list_of_words_is_damaged"))?;
        let (encoder, decoder) = (load(ENCODER)?, load(DECODER)?);
        let id = |name: &str| decoder.node_id(name).map_err(|e| e.to_string());
        let mut past = Vec::new();
        for layer in 0.. {
            if id(&format!("past_key_values.{layer}.decoder.key")).is_err() {
                break;
            }
            for part in [
                "decoder.key",
                "decoder.value",
                "encoder.key",
                "encoder.value",
            ] {
                past.push([
                    id(&format!("past_key_values.{layer}.{part}"))?,
                    id(&format!("present.{layer}.{part}"))?,
                ]);
            }
        }
        let ends = [
            id("input_ids")?,
            id("encoder_hidden_states")?,
            id("logits")?,
        ];
        Ok(Self {
            options,
            mel: Mel::new(),
            encoder,
            decoder,
            past,
            ends,
            words,
        })
    }

    /// What is said in a sound at `RATE`. Empty if nobody speaks, and nothing if it was stopped.
    pub fn listen(
        &self,
        sound: &[f32],
        how: How,
        stop: &AtomicBool,
        tell: &dyn Fn(usize),
    ) -> Result<Option<String>, String> {
        let mut said = String::new();
        for piece in pieces(sound) {
            tell(piece.start);
            let Some(text) = self.part(&level(&sound[piece]), how, stop)? else {
                return Ok(None);
            };
            join(&mut said, &text);
        }
        Ok(Some(said))
    }

    /// What is said in one piece. Where a quiet voice follows a loud one, or the language changes, the
    /// model can stop writing long before the end, so a piece it wrote too little about is heard
    /// again in halves.
    fn part(&self, sound: &[f32], how: How, stop: &AtomicBool) -> Result<Option<String>, String> {
        if sound.iter().all(|sample| sample.abs() < SILENT) {
            return Ok(Some(String::new()));
        }
        let Some((words, whole)) = self.piece(sound, how, stop)? else {
            return Ok(None);
        };
        let text = self.text(&words).trim().to_owned();
        if sound.len() <= SHORT * 2 || whole && !sparse(&text, sound) {
            return Ok(Some(text));
        }
        let middle = sound.len() / 2;
        let cut = quietest(sound, middle - SHORT / 2..middle + SHORT / 2);
        let (first, second) = sound.split_at(cut);
        let Some(mut halves) = self.part(first, how, stop)? else {
            return Ok(None);
        };
        let Some(second) = self.part(second, how, stop)? else {
            return Ok(None);
        };
        join(&mut halves, &second);
        // Somebody who only speaks slowly is better understood in one go.
        let more = size(&halves) > size(&text) * 1.2;
        Ok(Some(if whole && !more { text } else { halves }))
    }

    /// The words of one piece, and whether it came to an end by itself.
    fn piece(
        &self,
        sound: &[f32],
        how: How,
        stop: &AtomicBool,
    ) -> Result<Option<(Vec<usize>, bool)>, String> {
        if stop.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let told = |e: rten::RunError| e.to_string();
        let short = || tr!("speech.hear.the_model_gave_no_answer").to_owned();
        // Less than this is no word, and too little for the model to look at.
        let mut sound = std::borrow::Cow::from(sound);
        if sound.len() < RATE / 2 {
            sound.to_mut().resize(RATE / 2, 0.0);
        }
        let seen = self.mel.of(&sound);
        let seen = NdTensor::from_data([1, seen.len() / BANDS, BANDS], seen);
        let id = |name: &str| self.encoder.node_id(name).map_err(|e| e.to_string());
        // The other things it could tell, when each word was said, are not asked for.
        let heard = (self.encoder)
            .run(
                vec![(id("input_features")?, seen.into())],
                &[id("last_hidden_state")?],
                Some(self.options.clone()),
            )
            .map_err(told)?;
        let heard = heard.into_iter().next().ok_or_else(short)?;
        let tongue = how.tongue.map_or(ANY, |i| TONGUES[i]);
        let mode = if how.clean { CLEAN } else { VERBATIM };
        let mut next = vec![13_764, 7, 4, 5, mode, tongue];
        let mut kept: Vec<Value> = (0..self.past.len())
            .map(|i| Tensor::<f32>::zeros(&[1, if i % 4 < 2 { 4 } else { 8 }, 0, 128]).into())
            .collect();
        let nothing: Value = Tensor::<f32>::zeros(&[1, 0, 1024]).into();
        let [last, hidden, marks] = self.ends;
        let mut written = Vec::new();
        for step in 0..LONGEST {
            if stop.load(Ordering::Relaxed) {
                return Ok(None);
            }
            // What it heard goes in once. From then on it is in what the model remembers.
            let sound = if step == 0 { &heard } else { &nothing };
            let mut inputs: Vec<(NodeId, ValueOrView)> = vec![
                (last, NdTensor::from_data([1, next.len()], next).into()),
                (hidden, sound.into()),
            ];
            let mut wanted = vec![marks];
            let mut still = Vec::new();
            for (i, value) in kept.drain(..).enumerate() {
                if step > 0 && i % 4 >= 2 {
                    still.push((i, value));
                } else {
                    wanted.push(self.past[i][1]);
                    inputs.push((self.past[i][0], value.into()));
                }
            }
            for (i, value) in &still {
                inputs.push((self.past[*i][0], value.into()));
            }
            let mut out = (self.decoder)
                .run(inputs, &wanted, Some(self.options.clone()))
                .map_err(told)?
                .into_iter();
            let rows: Tensor<f32> = (out.next().ok_or_else(short)?)
                .try_into()
                .map_err(|_| short())?;
            let rows: NdTensorView<f32, 3> = rows.nd_view();
            let row = rows.slice((0, rows.size(1) - 1));
            let (word, _) = (row.iter().copied().enumerate())
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .ok_or_else(short)?;
            if word == END {
                return Ok(Some((written, true)));
            }
            written.push(word);
            if let Some(more) = super::circles(&written) {
                written.truncate(written.len() - more);
                return Ok(Some((written, false)));
            }
            next = vec![word as i32];
            let mut still = still.into_iter().peekable();
            for i in 0..self.past.len() {
                let value = match still.next_if(|(n, _)| *n == i) {
                    Some((_, value)) => value,
                    None => out.next().ok_or_else(short)?,
                };
                kept.push(value);
            }
        }
        Ok(Some((written, false)))
    }

    fn text(&self, words: &[usize]) -> String {
        let bytes = words.iter().filter_map(|word| self.words.get(*word));
        String::from_utf8_lossy(&bytes.flatten().copied().collect::<Vec<u8>>()).into_owned()
    }
}

/// The words in the model's own file, by their numbers. Signs are left empty.
fn vocabulary(file: &[u8]) -> Option<Vec<Vec<u8>>> {
    let file: serde_json::Value = serde_json::from_slice(file).ok()?;
    let listed = file.get("model")?.get("vocab")?.as_object()?;
    let mut words = vec![Vec::new(); listed.len()];
    for (word, number) in listed {
        let number = number.as_u64()? as usize;
        let byte = (word.strip_prefix("<0x")).and_then(|w| w.strip_suffix('>'));
        let byte = byte.and_then(|hex| u8::from_str_radix(hex, 16).ok());
        *words.get_mut(number)? = match byte {
            Some(byte) => vec![byte],
            None if number < SIGNS => Vec::new(),
            None => word.replace('\u{2581}', " ").into_bytes(),
        };
    }
    Some(words)
}

/// Where a sound is cut: one piece starts where the last ends, so no word is lost or heard twice.
fn pieces(sound: &[f32]) -> Vec<Range<usize>> {
    let mut all = Vec::new();
    let mut from = 0;
    while sound.len() - from > PIECE {
        let cut = quietest(sound, from + PIECE - SEARCH..from + PIECE);
        all.push(from..cut);
        from = cut;
    }
    if from < sound.len() {
        all.push(from..sound.len());
    }
    all
}

/// The middle of the quietest moment in a part of a sound.
fn quietest(sound: &[f32], within: Range<usize>) -> usize {
    let loud = |at: usize| -> f32 { sound[at..at + QUIET].iter().map(|s| s * s).sum() };
    (within.start..within.end - QUIET)
        .step_by(QUIET / 4)
        .map(|at| (at, loud(at)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(within.start, |(at, _)| at + QUIET / 2)
}

/// Puts what comes next behind what is there. Chinese and Japanese stand without a space.
fn join(said: &mut String, more: &str) {
    let tight = |c: char| matches!(c as u32, 0x3000..=0x30ff | 0x3400..=0x9fff | 0xff00..=0xffef);
    let (Some(end), Some(start)) = (said.chars().last(), more.chars().next()) else {
        return said.push_str(more);
    };
    if !tight(end) && !tight(start) {
        said.push(' ');
    }
    said.push_str(more);
}

/// The same sound with quiet voices about as loud as the loudest one, since the model passes over
/// somebody who is much quieter than whoever spoke just before.
fn level(sound: &[f32]) -> Vec<f32> {
    /// The most a voice is raised.
    const MOST: f32 = 30.0;
    let loud: Vec<f32> = (sound.chunks(RATE))
        .map(|part| (part.iter().map(|s| s * s).sum::<f32>() / part.len() as f32).sqrt())
        .collect();
    let most = loud.iter().fold(0.0f32, |most, v| most.max(*v));
    let gain: Vec<f32> = (0..loud.len())
        .map(|i| {
            // With the seconds around it, so that a pause stays as quiet as it was next to the voice.
            let near = &loud[i.saturating_sub(1)..(i + 2).min(loud.len())];
            let near = near.iter().fold(0.0f32, |most, v| most.max(*v));
            if near < SILENT {
                1.0
            } else {
                (most / near).min(MOST)
            }
        })
        .collect();
    let at = |i: usize| gain[i.min(gain.len() - 1)];
    (sound.iter().enumerate())
        .map(|(i, sample)| {
            // It changes from the middle of one second to the middle of the next.
            let place = (i as f32 / RATE as f32 - 0.5).max(0.0);
            let (low, share) = (at(place as usize), place.fract());
            sample * (low + (at(place as usize + 1) - low) * share)
        })
        .collect()
}

/// Letters of a text. A sign of Chinese, Japanese or Korean takes as long to say as a few others.
fn size(text: &str) -> f32 {
    let letters = text.chars().filter(|letter| letter.is_alphanumeric());
    letters
        .map(|l| if l >= '\u{2E80}' { 2.5 } else { 1.0 })
        .sum()
}

/// Whether a text is much too short for all that is heard. Where there is no text at all, there is
/// no speech, and looking closer would only find words in noise.
fn sparse(text: &str, sound: &[f32]) -> bool {
    /// Letters in a second of sound. People say about twelve.
    const FEW: f32 = 9.0;
    /// Loudness of the faintest voice, about -66 dB.
    const FAINT: f32 = 0.0005;
    let window = RATE / 10;
    // Not next to the loudest: a quiet voice after a loud one is what is most easily missed.
    let heard = (sound.chunks(window))
        .filter(|part| part.iter().map(|s| s * s).sum::<f32>() > window as f32 * FAINT * FAINT)
        .count();
    !text.is_empty() && size(text) < heard as f32 / 10.0 * FEW
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_sound_is_cut_where_it_is_quiet_and_nothing_is_left_out() {
        let mut sound = vec![0.5f32; 80 * RATE];
        let pause = 28 * RATE..28 * RATE + RATE / 2;
        sound[pause.clone()].fill(0.0);
        let all = pieces(&sound);
        assert!(pause.contains(&all[0].end));
        assert_eq!((all[0].start, all.last().unwrap().end), (0, sound.len()));
        assert!(all.windows(2).all(|two| two[0].end == two[1].start));
        assert!(all.iter().all(|piece| piece.len() <= PIECE));
        assert!(pieces(&[]).is_empty());
    }

    #[test]
    fn a_quiet_voice_is_raised_and_a_loud_one_and_silence_are_not() {
        let mut sound = vec![0.3f32; 30 * RATE];
        sound[10 * RATE..20 * RATE].fill(0.02);
        sound[20 * RATE..].fill(0.0);
        let all = level(&sound);
        assert_eq!(all.len(), sound.len());
        assert!((all[5 * RATE] - 0.3).abs() < 1e-3 && (all[15 * RATE] - 0.3).abs() < 1e-3);
        assert!(all[25 * RATE] == 0.0 && all.iter().all(|v| *v <= 0.31));
        assert!(level(&[]).is_empty());
    }

    #[test]
    fn too_few_words_for_the_sound_are_noticed() {
        let mut sound = vec![0.3f32; 30 * RATE];
        let said = "about twelve letters each second ".repeat(12);
        assert!(!sparse(&said, &sound));
        assert!(sparse(&said[..100], &sound));
        assert!(!sparse("", &sound));
        // A quiet voice after a loud one counts, a pause does not.
        sound[8 * RATE..].fill(0.002);
        assert!(sparse(&said[..100], &sound));
        sound[8 * RATE..].fill(0.0);
        assert!(!sparse(&said[..100], &sound));
    }

    #[test]
    fn pieces_are_joined_the_way_their_language_is_written() {
        let mut said = String::new();
        for part in ["", "Ciao.", "", "Come va?"] {
            join(&mut said, part);
        }
        assert_eq!(said, "Ciao. Come va?");
        let mut said = "今日は。".to_owned();
        join(&mut said, "元気");
        assert_eq!(said, "今日は。元気");
    }

    #[test]
    fn its_words_are_read_from_its_own_file() {
        let mut list: Vec<String> = (0..255).map(|i| format!(r#""<|{i}|>":{i}"#)).collect();
        list.extend([r#""<0xC3>":255"#, r#""<0xA8>":256"#, r#""▁caff":257"#].map(String::from));
        let file = format!(r#"{{"model":{{"vocab":{{{}}}}}}}"#, list.join(","));
        let words = vocabulary(file.as_bytes()).unwrap();
        let all = [3, 257, 255, 256].map(|i: usize| words[i].clone()).concat();
        assert_eq!(String::from_utf8(all).unwrap(), " caffè");
        assert!(vocabulary(b"{}").is_none());
    }
}
