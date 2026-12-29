//! Runs Supertonic 3, which reads text aloud straight from its letters.

use rten::{Model, NodeId, RunOptions, Value, ValueOrView};
use rten_tensor::prelude::*;
use rten_tensor::{NdTensor, Tensor};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use unicode_normalization::UnicodeNormalization;

/// Samples in a second of what it says.
pub const RATE: u32 = 44_100;
/// The languages it knows, by what it calls them.
pub const TONGUES: [&str; 31] = [
    "ar", "bg", "hr", "cs", "da", "nl", "en", "et", "fi", "fr", "de", "el", "hi", "hu", "id", "it",
    "ja", "ko", "lv", "lt", "pl", "pt", "ro", "ru", "sk", "sl", "es", "sv", "tr", "uk", "vi",
];
/// What they are called in the settings, after the choice to leave it to the model.
pub const NAMES: [&str; 32] = [
    "Automatic",
    "Arabic",
    "Bulgarian",
    "Croatian",
    "Czech",
    "Danish",
    "Dutch",
    "English",
    "Estonian",
    "Finnish",
    "French",
    "German",
    "Greek",
    "Hindi",
    "Hungarian",
    "Indonesian",
    "Italian",
    "Japanese",
    "Korean",
    "Latvian",
    "Lithuanian",
    "Polish",
    "Portuguese",
    "Romanian",
    "Russian",
    "Slovak",
    "Slovenian",
    "Spanish",
    "Swedish",
    "Turkish",
    "Ukrainian",
    "Vietnamese",
];
/// A few words in each of them, to try a voice with.
pub const LINES: [&str; 31] = [
    "مرحبا، هكذا يبدو صوتي عندما أقرأ لك.",
    "Здравей, така звучи гласът ми, когато ти чета.",
    "Bok, ovako zvuči moj glas dok ti čitam.",
    "Ahoj, takhle zní můj hlas, když ti předčítám.",
    "Hej, sådan lyder min stemme, når jeg læser op for dig.",
    "Hallo, zo klinkt mijn stem als ik je voorlees.",
    "Hello, this is how my voice sounds when I read to you.",
    "Tere, nii kõlab mu hääl, kui ma sulle ette loen.",
    "Hei, tältä ääneni kuulostaa, kun luen sinulle.",
    "Bonjour, voici ma voix quand je te lis un texte.",
    "Hallo, so klingt meine Stimme, wenn ich dir vorlese.",
    "Γεια σου, έτσι ακούγεται η φωνή μου όταν σου διαβάζω.",
    "नमस्ते, जब मैं पढ़ती हूँ तो मेरी आवाज़ ऐसी लगती है।",
    "Szia, így szól a hangom, amikor felolvasok neked.",
    "Halo, beginilah suara saya saat membacakan untuk Anda.",
    "Ciao, questa è la mia voce quando leggo per te.",
    "こんにちは。読み上げるときの私の声です。",
    "안녕하세요, 제가 글을 읽을 때의 목소리입니다.",
    "Sveiki, šādi skan mana balss, kad es tev lasu.",
    "Labas, taip skamba mano balsas, kai tau skaitau.",
    "Cześć, tak brzmi mój głos, kiedy ci czytam.",
    "Olá, é assim que soa a minha voz quando leio para ti.",
    "Bună, așa sună vocea mea când îți citesc.",
    "Привет, так звучит мой голос, когда я тебе читаю.",
    "Ahoj, takto znie môj hlas, keď ti čítam.",
    "Živijo, tako zveni moj glas, ko ti berem.",
    "Hola, así suena mi voz cuando te leo.",
    "Hej, så här låter min röst när jag läser för dig.",
    "Merhaba, sana okurken sesim böyle geliyor.",
    "Привіт, так звучить мій голос, коли я тобі читаю.",
    "Xin chào, đây là giọng của tôi khi đọc cho bạn nghe.",
];
/// Its place among them.
pub const ENGLISH: usize = 6;
/// What it is told when the language is not known.
const ANY: &str = "na";
/// The files of its voices are named after them.
pub const VOICES: [&str; 10] = ["F1", "F2", "F3", "F4", "F5", "M1", "M2", "M3", "M4", "M5"];
pub const CALLED: [&str; 10] = [
    "Woman 1", "Woman 2", "Woman 3", "Woman 4", "Woman 5", "Man 1", "Man 2", "Man 3", "Man 4",
    "Man 5",
];

/// How often it goes over a piece. More sounds no better, fewer sounds rough.
const STEPS: usize = 8;
/// Samples for each step in time of what it paints a voice in, and how many numbers each has.
const CHUNK: usize = 512 * 6;
const DEEP: usize = 144;
/// The most letters it reads at once, and in Korean and Japanese.
const LETTERS: usize = 300;
const SIGNS: usize = 120;
/// Seconds of silence between two pieces, and between two paragraphs.
const PAUSE: f32 = 0.3;
const REST: f32 = 0.6;

/// How something is to be read.
#[derive(Clone, Copy)]
pub struct How {
    /// Its number in `VOICES`.
    pub voice: usize,
    /// Its number in `TONGUES`, or nothing to leave it to the model.
    pub tongue: Option<usize>,
    pub speed: f32,
}

pub struct Voice {
    length: Model,
    letters: Model,
    paint: Model,
    sound: Model,
    options: RunOptions,
    /// The number of every letter, by its place in Unicode. Less than nothing for unknown ones.
    known: Vec<i32>,
}

/// The two ways a voice is told to the model.
struct Style {
    ttl: Value,
    dp: Value,
}

impl Voice {
    pub fn open(folder: &Path, options: RunOptions) -> Result<Self, String> {
        let load = |name: &str| Model::load_file(folder.join(name)).map_err(|e| e.to_string());
        let known = std::fs::read(folder.join("unicode_indexer.json"));
        let known = serde_json::from_slice(&known.map_err(|e| e.to_string())?);
        Ok(Self {
            length: load("duration_predictor.onnx")?,
            letters: load("text_encoder.onnx")?,
            paint: load("vector_estimator.onnx")?,
            sound: load("vocoder.onnx")?,
            options,
            known: known.map_err(|e| e.to_string())?,
        })
    }

    /// Reads a text aloud, in samples at `RATE`. Empty if there is nothing in it to read, and
    /// nothing if it was stopped.
    pub fn say(
        &self,
        folder: &Path,
        text: &str,
        how: How,
        stop: &AtomicBool,
        tell: &dyn Fn(usize, usize),
    ) -> Result<Option<Vec<f32>>, String> {
        let style = style(&folder.join(format!("{}.json", VOICES[how.voice])))?;
        let tongue = how.tongue.map_or(ANY, |i| TONGUES[i]);
        let most = match tongue {
            "ko" | "ja" => SIGNS,
            _ if text.chars().any(|c| c as u32 >= 0x3000) => SIGNS,
            _ => LETTERS,
        };
        let all = pieces(text, most);
        let mut out = Vec::new();
        for (i, (piece, first)) in all.iter().enumerate() {
            tell(i, all.len());
            let ids = self.ids(piece, tongue);
            if ids.is_empty() {
                continue;
            }
            if !out.is_empty() {
                let rest = if *first { REST } else { PAUSE };
                out.resize(out.len() + (rest * RATE as f32) as usize, 0.0);
            }
            let Some(more) = self.piece(ids, &style, how.speed, stop)? else {
                return Ok(None);
            };
            out.extend(more);
        }
        Ok(Some(out))
    }

    /// The numbers of the letters of a piece between the marks of its language. None if nothing of
    /// it can be said.
    fn ids(&self, piece: &str, tongue: &str) -> Vec<i32> {
        let number = |c: char| self.known.get(c as usize).copied().filter(|id| *id >= 0);
        let plain = plain(piece);
        if !plain
            .chars()
            .any(|c| c.is_alphanumeric() && number(c).is_some())
        {
            return Vec::new();
        }
        let whole = format!("<{tongue}>{plain}</{tongue}>");
        whole.chars().filter_map(number).collect()
    }

    fn piece(
        &self,
        ids: Vec<i32>,
        style: &Style,
        speed: f32,
        stop: &AtomicBool,
    ) -> Result<Option<Vec<f32>>, String> {
        if stop.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let count = ids.len();
        let mut noise = Noise(0x9e37_79b9_7f4a_7c15);
        let ids: Value = NdTensor::from_data([1, count], ids).into();
        let mask: Value = NdTensor::from_data([1, 1, count], vec![1.0f32; count]).into();
        let long = self.run(
            &self.length,
            &[
                ("text_ids", &ids),
                ("style_dp", &style.dp),
                ("text_mask", &mask),
            ],
        )?;
        let long = long.iter().next().copied().unwrap_or(0.0) / speed;
        // More than this is a mistake of the model, and would fill the memory.
        let samples = (long.clamp(0.1, 120.0) * RATE as f32) as usize;
        let wide = samples.div_ceil(CHUNK);
        let letters: Value = self
            .run(
                &self.letters,
                &[
                    ("text_ids", &ids),
                    ("style_ttl", &style.ttl),
                    ("text_mask", &mask),
                ],
            )?
            .into();
        let there: Value = NdTensor::from_data([1, 1, wide], vec![1.0f32; wide]).into();
        let steps: Value = NdTensor::from_data([1], vec![STEPS as f32]).into();
        let start: Vec<f32> = (0..DEEP * wide).map(|_| noise.next()).collect();
        let mut painted: Value = NdTensor::from_data([1, DEEP, wide], start).into();
        for step in 0..STEPS {
            if stop.load(Ordering::Relaxed) {
                return Ok(None);
            }
            let now: Value = NdTensor::from_data([1], vec![step as f32]).into();
            painted = self
                .run(
                    &self.paint,
                    &[
                        ("noisy_latent", &painted),
                        ("text_emb", &letters),
                        ("style_ttl", &style.ttl),
                        ("latent_mask", &there),
                        ("text_mask", &mask),
                        ("current_step", &now),
                        ("total_step", &steps),
                    ],
                )?
                .into();
        }
        let sound = self.run(&self.sound, &[("latent", &painted)])?;
        Ok(Some(sound.iter().copied().take(samples).collect()))
    }

    /// Runs one of the models, each of which has one answer.
    fn run(&self, model: &Model, given: &[(&str, &Value)]) -> Result<Tensor<f32>, String> {
        let mut inputs: Vec<(NodeId, ValueOrView)> = Vec::with_capacity(given.len());
        for (name, value) in given {
            inputs.push((
                model.node_id(name).map_err(|e| e.to_string())?,
                (*value).into(),
            ));
        }
        let out = model.run(inputs, model.output_ids(), Some(self.options.clone()));
        (out.map_err(|e| e.to_string())?.into_iter().next())
            .and_then(|value| value.try_into().ok())
            .ok_or_else(|| "The model gave no answer".into())
    }
}

/// Reads the file of a voice.
fn style(path: &Path) -> Result<Style, String> {
    let file = std::fs::read(path).map_err(|e| e.to_string())?;
    let file: serde_json::Value = serde_json::from_slice(&file).map_err(|e| e.to_string())?;
    let part = |name: &str, shape: [usize; 3]| -> Option<Value> {
        let mut flat = Vec::new();
        for row in file.get(name)?.get("data")?.as_array()? {
            for row in row.as_array()? {
                for number in row.as_array()? {
                    flat.push(number.as_f64()? as f32);
                }
            }
        }
        (flat.len() == shape.iter().product::<usize>())
            .then(|| NdTensor::from_data(shape, flat).into())
    };
    (part("style_ttl", [1, 50, 256]).zip(part("style_dp", [1, 8, 16])))
        .map(|(ttl, dp)| Style { ttl, dp })
        .ok_or_else(|| tr!("speech.say.the_file_of_the_voice_is_damaged").into())
}

/// Text the way the model was taught: accents beside their letters, no signs it would stumble over,
/// and a sign at its end.
fn plain(text: &str) -> String {
    let mut out = String::new();
    for c in text.nfkd() {
        let c = match c {
            '\u{2010}'..='\u{2015}' => '-',
            '\u{201c}' | '\u{201d}' | '\u{201e}' | '«' | '»' => '"',
            '\u{2018}' | '\u{2019}' | '´' | '`' => '\'',
            '_' | '[' | ']' | '|' | '/' | '\\' | '#' | '*' | '<' | '>' | '→' | '←' | '•' => {
                ' '
            }
            c if c.is_whitespace() => ' ',
            c => c,
        };
        let double = out.ends_with(c) && matches!(c, ' ' | '"' | '\'');
        if double {
            continue;
        }
        if matches!(c, ',' | '.' | '!' | '?' | ';' | ':') && out.ends_with(' ') {
            out.pop();
        }
        out.push(c);
    }
    let mut out = out.trim().to_owned();
    if !out.is_empty() && !out.ends_with(|c: char| ".!?;:,'\")]}…。」』】〉》".contains(c))
    {
        out.push('.');
    }
    out
}

/// Cuts a text into what is read at once, and tells which pieces begin a paragraph. Cuts at the end
/// of a sentence where it can, then after a comma, then between words, then anywhere.
fn pieces(text: &str, most: usize) -> Vec<(String, bool)> {
    let mut all = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let mut rest = line;
        let mut first = true;
        while !rest.is_empty() {
            let end = rest.char_indices().nth(most).map_or(rest.len(), |(i, _)| i);
            let cut = if end == rest.len() {
                end
            } else {
                let part = &rest[..end];
                let after = |signs: &str| {
                    let mut ends = part.char_indices().rev().filter(|(i, c)| {
                        let next = rest[i + c.len_utf8()..].chars().next();
                        // The dot in 3.14 ends nothing. Signs of the East need no space.
                        signs.contains(*c)
                            && (!c.is_ascii() || next.is_none_or(char::is_whitespace))
                    });
                    ends.next().map(|(i, c)| i + c.len_utf8())
                };
                (after(".!?…。！？"))
                    .or_else(|| after(",;:、，"))
                    .or_else(|| part.rfind(char::is_whitespace).filter(|i| *i > 0))
                    .unwrap_or(end)
            };
            all.push((rest[..cut].trim().to_owned(), first));
            first = false;
            rest = rest[cut..].trim_start();
        }
    }
    all
}

/// The noise a voice is painted out of. The same for every piece, so the same text sounds the same.
struct Noise(u64);

impl Noise {
    fn even(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }

    /// The next one, spread like a bell.
    fn next(&mut self) -> f32 {
        let far = (-2.0 * self.even().ln()).sqrt();
        (far * (std::f64::consts::TAU * self.even()).cos()) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_cut_at_the_ends_of_its_sentences_and_keeps_every_word() {
        let text = "Uno due tre. Quattro vale 3.14 circa, cinque sei\n\nSette";
        let all = pieces(text, 30);
        assert_eq!(all[0], ("Uno due tre.".into(), true));
        assert_eq!(all.last().unwrap(), &("Sette".into(), true));
        let words = |text: &str| {
            text.split_whitespace()
                .map(String::from)
                .collect::<Vec<_>>()
        };
        let joined: Vec<&str> = all.iter().map(|(piece, _)| piece.as_str()).collect();
        assert_eq!(words(&joined.join(" ")), words(text));
        assert!(all.iter().all(|(piece, _)| piece.chars().count() <= 30));
        assert_eq!(pieces(&"a".repeat(70), 30).len(), 3);
        assert!(pieces(" \n ", 30).is_empty());
    }

    #[test]
    fn signs_it_would_stumble_over_are_made_plain() {
        assert_eq!(plain("“Hello”  – world"), "\"Hello\" - world.");
        assert_eq!(plain("a/b , c!"), "a b, c!");
        assert_eq!(plain("è"), "e\u{300}.");
        assert_eq!(plain(" "), "");
    }

    #[test]
    fn its_noise_is_spread_like_a_bell() {
        let mut noise = Noise(7);
        let all: Vec<f32> = (0..20_000).map(|_| noise.next()).collect();
        let mean = all.iter().sum::<f32>() / 20_000.0;
        let spread = all.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / 20_000.0;
        assert!(mean.abs() < 0.03 && (spread - 1.0).abs() < 0.05);
    }
}
