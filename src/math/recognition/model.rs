//! Runs TexTeller 3, which looks at a picture once and then writes its LaTeX word by word.

use super::ink_to_image::SIDE;
use rten::{Model, NodeId, RunOptions, ThreadPool, Value, ValueOrView};
use rten_tensor::prelude::*;
use rten_tensor::{NdTensor, NdTensorView, Tensor};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The words it writes with, one in a line. Those left empty are never picked: signs with a meaning
/// of their own, and letters no formula has.
const WORDS: &str = include_str!("../../../assets/tables/math-words.txt");
const BEGIN: i32 = 0;
const END: usize = 2;
const LAYERS: usize = 12;
/// The most words of one formula. It writes about twenty of them in a second.
const LONGEST: usize = 400;

pub struct Eyes {
    encoder: Model,
    decoder: Model,
    options: RunOptions,
    /// What it remembers of each layer: the name it is handed in by and the one it comes back by.
    past: Vec<[NodeId; 2]>,
    /// The last word, the picture as the encoder saw it, whether there is a past, and the marks it
    /// gives every word.
    ends: [NodeId; 4],
    words: Vec<&'static str>,
}

impl Eyes {
    pub fn open(encoder: &Path, decoder: &Path) -> Result<Self, String> {
        let load = |path: &Path| Model::load_file(path).map_err(|e| e.to_string());
        let (encoder, decoder) = (load(encoder)?, load(decoder)?);
        let id = |name: &str| decoder.node_id(name).map_err(|e| e.to_string());
        let mut past = Vec::with_capacity(LAYERS * 4);
        for i in 0..LAYERS * 4 {
            let side = ["decoder", "encoder"][i / 2 % 2];
            let part = ["key", "value"][i % 2];
            past.push([
                id(&format!("past_key_values.{}.{side}.{part}", i / 4))?,
                id(&format!("present.{}.{side}.{part}", i / 4))?,
            ]);
        }
        let ends = [
            id("input_ids")?,
            id("encoder_hidden_states")?,
            id("use_cache_branch")?,
            id("logits")?,
        ];
        // The other half of the processor keeps the board smooth.
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get() / 2);
        let pool = Arc::new(ThreadPool::with_num_threads(threads.clamp(1, 4)));
        Ok(Self {
            options: RunOptions::default().with_thread_pool(Some(pool)),
            words: WORDS.lines().collect(),
            encoder,
            decoder,
            past,
            ends,
        })
    }

    /// What it reads in a picture, and how sure it is of the word it is least sure of. Nothing if it
    /// was stopped or only repeats itself, as it does where there is nothing to read.
    pub fn read(
        &self,
        picture: Vec<f32>,
        stop: &AtomicBool,
    ) -> Result<Option<(String, f64)>, String> {
        let told = |e: rten::RunError| e.to_string();
        let picture = NdTensor::from_data([1, 1, SIDE, SIDE], picture);
        let seen: Value = (self.encoder)
            .run_one(picture.into(), Some(self.options.clone()))
            .map_err(told)?;
        let [last, hidden, cached, marks] = self.ends;
        let mut kept: Vec<Value> = (0..LAYERS * 4)
            .map(|_| Tensor::<f32>::zeros(&[1, 16, 0, 64]).into())
            .collect();
        let mut written: Vec<usize> = Vec::new();
        let mut least = 1.0f64;
        for step in 0..LONGEST {
            if stop.load(Ordering::Relaxed) {
                return Ok(None);
            }
            let before = written.last().map_or(BEGIN, |word| *word as i32);
            let mut inputs: Vec<(NodeId, ValueOrView)> = vec![
                (last, NdTensor::from_data([1, 1], vec![before]).into()),
                (hidden, (&seen).into()),
                (
                    cached,
                    NdTensor::from_data([1], vec![i32::from(step > 0)]).into(),
                ),
            ];
            let mut wanted = vec![marks];
            // What it remembers of the picture never changes after the first step.
            let mut still = Vec::new();
            for (i, value) in kept.drain(..).enumerate() {
                if step > 0 && i / 2 % 2 == 1 {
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
            let short = || tr!("reader.model.the_recognizer_gave_no_answer").to_owned();
            let row: Tensor<f32> = (out.next().ok_or_else(short)?)
                .try_into()
                .map_err(|_| short())?;
            let row: NdTensorView<f32, 3> = row.nd_view();
            let row: Vec<f32> = row.slice((0, 0)).iter().copied().collect();
            let (word, sure) = self.pick(&row).ok_or_else(short)?;
            least = least.min(sure);
            if word == END {
                let words = written.iter().map(|word| self.words[*word]).collect();
                return Ok(Some((words, least)));
            }
            written.push(word);
            if repeats(&written) {
                return Ok(None);
            }
            let mut still = still.into_iter().peekable();
            for i in 0..LAYERS * 4 {
                let value = match still.next_if(|(n, _)| *n == i) {
                    Some((_, value)) => value,
                    None => out.next().ok_or_else(short)?,
                };
                kept.push(value);
            }
        }
        Ok(None)
    }

    /// The word with the highest mark, and its share among all of them.
    fn pick(&self, marks: &[f32]) -> Option<(usize, f64)> {
        let known = |i: usize| i == END || self.words.get(i).is_some_and(|word| !word.is_empty());
        let (best, top) = (marks.iter().copied().enumerate())
            .filter(|(i, _)| known(*i))
            .max_by(|a, b| a.1.total_cmp(&b.1))?;
        let all: f64 = marks.iter().map(|mark| f64::from(mark - top).exp()).sum();
        Some((best, 1.0 / all))
    }
}

/// Whether the end is the same few words over and over.
fn repeats(words: &[usize]) -> bool {
    (1..=8).any(|long: usize| {
        let times = 12usize.div_ceil(long).max(4);
        words.len() >= long * times
            && (words.iter().rev())
                .zip(words.iter().rev().skip(long))
                .take(long * (times - 1))
                .all(|(a, b)| a == b)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_notices_when_the_model_goes_in_circles() {
        assert!(repeats(&[7; 12]) && !repeats(&[7; 11]));
        let pair: Vec<usize> = [5, 6].repeat(6);
        assert!(repeats(&pair) && !repeats(&pair[1..]));
        let long: Vec<usize> = (0..40).collect();
        assert!(!repeats(&long));
    }

    #[test]
    fn the_words_are_those_the_model_was_taught() {
        let words: Vec<&str> = WORDS.lines().collect();
        assert_eq!(words.len(), 11_500);
        let ids = [265, 23, 92, 15, 22, 66, 22, 33, 25, 270];
        assert_eq!(ids.map(|i| words[i]).concat(), r"\[3x+2^2=5\]");
        assert!(words[BEGIN as usize].is_empty() && words[END].is_empty());
    }
}
