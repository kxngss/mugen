//! How far the reading of a file is. The thread that reads carries one of these, and whatever code
//! has its hands on the file tells it, however deep in a reader, without being handed anything.

use std::cell::RefCell;
use std::io::Read;
use std::sync::{Arc, Mutex, PoisonError};

/// What is being done to a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Doing {
    /// Its bytes come off the disk. Counted in bytes.
    #[default]
    Reading,
    /// Its insides are taken apart, which nobody can count.
    Unpacking,
    Pages,
    Objects,
    Pictures,
    Sounds,
    /// Several files, some of them pictures and some sounds.
    Files,
    /// Its pages are drawn, to be looked at before they are brought in.
    Drawing,
    /// It is on its way from the internet. Counted in bytes.
    Fetching,
    /// Formulas are looked for in it, which nobody can count.
    Looking,
    /// What is said in it is written down. Counted in seconds of the sound.
    Listening,
    /// It is read aloud, piece by piece.
    Speaking,
}

/// What is being done, how much of it is done, and how much there is. A total of 0 is unknown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Now {
    pub doing: Doing,
    pub done: u64,
    pub of: u64,
}

impl Now {
    pub fn new(doing: Doing, done: usize, of: usize) -> Self {
        Self {
            doing,
            done: done as u64,
            of: of as u64,
        }
    }

    /// The share that is done, where that says anything: one thing is under way until it is over.
    pub fn share(&self) -> Option<f32> {
        let bytes = matches!(self.doing, Doing::Reading | Doing::Fetching);
        let least = if bytes { 1 } else { 2 };
        (self.of >= least).then(|| (self.done as f64 / self.of as f64).clamp(0.0, 1.0) as f32)
    }

    /// What is going on, in words.
    pub fn words(&self) -> String {
        let counted = |many, one, count| match self.of {
            0 => crate::interface::i18n::t(many).to_owned(),
            1 => crate::interface::i18n::t(one).to_owned(),
            of => crate::interface::i18n::interpolate(
                crate::interface::i18n::t(count),
                &[
                    ("current", (self.done + 1).min(of).to_string()),
                    ("total", of.to_string()),
                ],
            ),
        };
        let mb = |bytes: u64| bytes as f64 / MB as f64;
        match self.doing {
            Doing::Reading if self.of >= MB => {
                tr!(
                    "progress.reading_current_of_total_mb",
                    current = format!("{:.0}", mb(self.done)),
                    total = format!("{:.0}", mb(self.of))
                )
            }
            Doing::Reading => tr!("progress.reading_the_file").into(),
            Doing::Unpacking => tr!("progress.unpacking").into(),
            Doing::Pages => counted(
                "progress.unpacking_page.many",
                "progress.unpacking_page.one",
                "progress.unpacking_page.count",
            ),
            Doing::Objects => counted(
                "progress.placing_object.many",
                "progress.placing_object.one",
                "progress.placing_object.count",
            ),
            Doing::Pictures => counted(
                "progress.decoding_picture.many",
                "progress.decoding_picture.one",
                "progress.decoding_picture.count",
            ),
            Doing::Sounds => counted(
                "progress.decoding_sound.many",
                "progress.decoding_sound.one",
                "progress.decoding_sound.count",
            ),
            Doing::Files => counted(
                "progress.opening_file.many",
                "progress.opening_file.one",
                "progress.opening_file.count",
            ),
            Doing::Drawing => counted(
                "progress.drawing_page.many",
                "progress.drawing_page.one",
                "progress.drawing_page.count",
            ),
            Doing::Fetching if self.of > 0 => {
                tr!(
                    "progress.downloaded_current_of_total_mb",
                    current = format!("{:.0}", mb(self.done)),
                    total = format!("{:.0}", mb(self.of))
                )
            }
            Doing::Fetching => tr!("progress.connecting").into(),
            Doing::Looking => tr!("progress.reading").into(),
            Doing::Listening => {
                let clock = |seconds: u64| crate::audio::clock(seconds as f64);
                tr!(
                    "progress.listened_to_current_of_total",
                    current = clock(self.done),
                    total = clock(self.of)
                )
            }
            Doing::Speaking if self.of > 1 => {
                tr!(
                    "progress.reading_part_current_of_total_aloud",
                    current = (self.done + 1).min(self.of),
                    total = self.of
                )
            }
            Doing::Speaking => tr!("progress.reading_aloud").into(),
        }
    }
}

const MB: u64 = 1 << 20;

/// What a thread and whoever waits for it look at together.
#[derive(Default)]
pub struct Progress(Mutex<Now>);

impl Progress {
    pub fn now(&self) -> Now {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn tell(&self, now: Now) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = now;
    }

    /// One more is done.
    pub fn next(&self) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).done += 1;
    }
}

thread_local! {
    static HERE: RefCell<Option<Arc<Progress>>> = const { RefCell::new(None) };
}

/// Does something that tells `progress` how far it is, or nobody.
pub fn within<T>(progress: Option<Arc<Progress>>, work: impl FnOnce() -> T) -> T {
    /// Puts back what was there, also when the work breaks off.
    struct Back(Option<Arc<Progress>>);
    impl Drop for Back {
        fn drop(&mut self) {
            HERE.set(self.0.take());
        }
    }
    let _back = Back(HERE.replace(progress));
    work()
}

/// What this thread tells, for others that help it.
pub fn here() -> Option<Arc<Progress>> {
    HERE.with_borrow(Clone::clone)
}

/// Says what this thread is at. Costs nothing where nobody waits.
pub fn tell(doing: Doing, done: usize, of: usize) {
    HERE.with_borrow(|here| {
        if let Some(progress) = here {
            progress.tell(Now::new(doing, done, of));
        }
    });
}

/// Reads all of something that is `size` bytes long, as far as anybody knows.
pub fn read(from: &mut impl Read, size: u64, to: &mut Vec<u8>) -> std::io::Result<()> {
    loop {
        tell(Doing::Reading, to.len(), size as usize);
        if from.by_ref().take(MB).read_to_end(to)? == 0 {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_counts_what_can_be_counted_and_claims_nothing_else() {
        let now = |doing, done, of| Now::new(doing, done, of);
        assert_eq!(now(Doing::Pages, 3, 12).words(), "Unpacking page 4 of 12");
        assert_eq!(now(Doing::Pages, 3, 12).share(), Some(0.25));
        assert_eq!(
            now(Doing::Pictures, 9, 9).words(),
            "Decoding picture 9 of 9"
        );
        // Nothing is known about how far along a single one is.
        assert_eq!(now(Doing::Pages, 0, 1).share(), None);
        assert_eq!(now(Doing::Unpacking, 0, 0).share(), None);
        assert_eq!(now(Doing::Reading, 5, 0).share(), None);
        let half = now(Doing::Reading, 20 << 20, 40 << 20);
        assert_eq!(
            (half.words(), half.share()),
            ("Reading 20 of 40 MB".into(), Some(0.5))
        );
        let part = now(Doing::Fetching, 48 << 20, 192 << 20);
        assert_eq!(
            (part.words(), part.share()),
            ("Downloaded 48 of 192 MB".into(), Some(0.25))
        );
        assert_eq!(now(Doing::Fetching, 0, 0).words(), "Connecting");
    }

    #[test]
    fn a_thread_tells_only_whoever_it_works_for() {
        let progress = Arc::new(Progress::default());
        tell(Doing::Pages, 1, 2);
        within(Some(progress.clone()), || {
            tell(Doing::Pages, 1, 2);
            within(None, || tell(Doing::Pictures, 0, 9));
            assert_eq!(progress.now(), Now::new(Doing::Pages, 1, 2));
            here().unwrap().next();
        });
        assert_eq!(progress.now().done, 2);
        assert!(here().is_none());

        let mut to = Vec::new();
        within(Some(progress.clone()), || {
            read(&mut &[7; 3000][..], 3000, &mut to).unwrap();
        });
        assert_eq!((to.len(), progress.now().share()), (3000, Some(1.0)));
    }
}
