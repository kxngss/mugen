//! Gets the models that are too large to come with Mugen, checks them, and keeps them on this
//! computer until they are deleted.

use crate::file::progress::{self, Doing};
use crate::file::{Coming, apart};
use rune_update::model::Checksum;
use rune_update::transport::{HttpRequest, Transport, UreqTransport, VerifiedBodyReader};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::Duration;

/// One file of a model.
pub struct Part {
    /// The address of its folder, at one state of it that never changes.
    pub from: &'static str,
    pub name: &'static str,
    pub size: u64,
    pub sum: &'static str,
}

/// A model on this computer, or one that could be.
pub struct Model {
    /// Its folders within Mugen's own, the outer one first.
    folder: [&'static str; 2],
    parts: &'static [Part],
    /// Whether it is here: not looked yet, no, yes.
    here: AtomicU8,
}

impl Model {
    pub const fn new(folder: [&'static str; 2], parts: &'static [Part]) -> Self {
        Self {
            folder,
            parts,
            here: AtomicU8::new(0),
        }
    }

    /// Bytes of all of it.
    pub fn size(&self) -> u64 {
        self.parts.iter().map(|part| part.size).sum()
    }

    pub fn parts(&self) -> &'static [Part] {
        self.parts
    }

    pub fn folder(&self) -> Option<PathBuf> {
        // Tests must not depend on what is on the computer they run on.
        if cfg!(test) {
            return None;
        }
        let cache = rune::dirs::AppDirs::new("mugen")?.cache().to_owned();
        Some(cache.join(self.folder[0]).join(self.folder[1]))
    }

    /// Whether all of it is on this computer.
    pub fn here(&self) -> bool {
        match self.here.load(Ordering::Relaxed) {
            0 => {
                let whole = |folder: PathBuf| {
                    self.parts.iter().all(|part| {
                        let file = std::fs::metadata(folder.join(part.name));
                        file.is_ok_and(|file| file.len() == part.size)
                    })
                };
                let here = self.folder().is_some_and(whole);
                self.here.store(1 + u8::from(here), Ordering::Relaxed);
                here
            }
            known => known == 2,
        }
    }

    /// Opens it with `open`, which is given its folder.
    pub fn open<T>(&self, open: impl FnOnce(&Path) -> Result<T, String>) -> Result<T, String> {
        let folder = self
            .folder()
            .ok_or(tr!("fetch.there_is_no_folder_for_the_model"))?;
        open(&folder).inspect_err(|_| {
            // A file that broke is fetched again the next time. One that is as it should be stays, or
            // a computer that cannot open it would download it over and over.
            for part in self.parts {
                let path = folder.join(part.name);
                if !sound(part, &path) {
                    let _ = std::fs::remove_file(path);
                }
            }
            self.here.store(0, Ordering::Relaxed);
        })
    }

    /// Deletes it from this computer.
    pub fn forget(&self) -> std::io::Result<()> {
        self.here.store(0, Ordering::Relaxed);
        let Some(folder) = self.folder() else {
            return Ok(());
        };
        match std::fs::remove_dir_all(&folder) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Downloads it on another thread, until `stop` is set.
    // shortcut: a file that breaks off is fetched from its beginning, ask for the missing range if
    // people on slow lines never get there.
    pub fn fetch(&'static self, stop: Arc<AtomicBool>) -> Coming<Result<(), String>> {
        apart(move || self.get(&stop))
    }

    /// The same on this thread.
    pub fn get(&self, stop: &AtomicBool) -> Result<(), String> {
        let folder = self
            .folder()
            .ok_or(tr!("fetch.there_is_no_folder_to_keep_it"))?;
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        tidy(&folder);
        let mut done = 0;
        for part in self.parts {
            let path = folder.join(part.name);
            let there = std::fs::metadata(&path).is_ok_and(|file| file.len() == part.size);
            if !there {
                get(part, &path, [done, self.size()], stop)?;
            }
            done += part.size;
        }
        self.here.store(0, Ordering::Relaxed);
        Ok(())
    }
}

/// Whether a file is what it should be, byte for byte.
fn sound(part: &Part, path: &Path) -> bool {
    let read = || -> std::io::Result<u64> {
        let sum = Checksum::from_hex_sha256(part.sum).map_err(std::io::Error::other)?;
        let mut file = VerifiedBodyReader::new(File::open(path)?, part.size, sum);
        std::io::copy(&mut file, &mut std::io::sink())
    };
    read().is_ok()
}

/// Takes away what downloads that broke off have left. A young one may still be under way.
fn tidy(folder: &Path) {
    const OLD: Duration = Duration::from_secs(24 * 3600);
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = file.path();
        let since = file.metadata().and_then(|about| about.modified());
        let past = since.ok().and_then(|since| since.elapsed().ok());
        if past.is_some_and(|past| past > OLD) && path.extension().is_some_and(|e| e == "part") {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// One file, which takes its name only once all of it is here and is what it should be.
fn get(part: &Part, path: &Path, [before, all]: [u64; 2], stop: &AtomicBool) -> Result<(), String> {
    let request = HttpRequest {
        url: format!("{}{}", part.from, part.name),
        headers: Vec::new(),
        // For all of it. Slow lines need hours, and there is Cancel.
        timeout: Some(Duration::from_secs(12 * 3600)),
    };
    let answer = UreqTransport::new()
        .get(&request)
        .map_err(|e| e.to_string())?;
    if answer.status != 200 {
        return Err(tr!("fetch.the_server_answered_name", name = answer.status));
    }
    let sum = Checksum::from_hex_sha256(part.sum).map_err(|e| e.to_string())?;
    let mut body = VerifiedBodyReader::new(answer.body, part.size, sum);
    // One that was cancelled may hold on to its file for a while yet.
    let way = path.with_extension(format!("{}.part", crate::object::fresh()));
    let copied = (|| -> std::io::Result<bool> {
        let mut file = File::create(&way)?;
        let mut piece = vec![0; 1 << 18];
        let mut done = before;
        loop {
            if stop.load(Ordering::Relaxed) {
                return Ok(false);
            }
            progress::tell(Doing::Fetching, done as usize, all as usize);
            let count = body.read(&mut piece)?;
            if count == 0 {
                file.sync_all()?;
                return Ok(true);
            }
            file.write_all(&piece[..count])?;
            done += count as u64;
        }
    })();
    let whole = copied
        .and_then(|whole| whole.then(|| std::fs::rename(&way, path)).transpose())
        .map_err(|e| e.to_string());
    if !matches!(whole, Ok(Some(()))) {
        let _ = std::fs::remove_file(&way);
    }
    whole?.ok_or_else(|| tr!("fetch.it_was_cancelled").into())
}
