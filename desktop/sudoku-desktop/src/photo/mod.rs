//! Reads the clues from a photo on another thread. Has no UI types beyond Rune's decoder.

mod decode;
mod error;

use std::{
    io,
    ops::ControlFlow,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
};

use rune::{Waker, task::Reply};
use sudoku_core::board::{Board, CellIndex};
use sudoku_scan::{Pixels, ScanError, Stage, scan};
use sudoku_store::Photo;

pub use decode::{Image, Source, decode};
pub use error::PhotoError;

#[derive(Debug)]
pub struct ScannedPhoto {
    pub original: Photo,
    /// The photo turned so that it matches the clues.
    pub upright: Image,
    pub clues: Board,
    pub uncertain: Vec<CellIndex>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    Opening,
    FindingGrid,
    ReadingClues,
}

impl Progress {
    pub fn message(self) -> &'static str {
        match self {
            Self::Opening => "Opening your photo…",
            Self::FindingGrid => "Finding the Sudoku grid…",
            Self::ReadingClues => "Reading the clues…",
        }
    }
}

#[derive(Default)]
struct Shared {
    cancelled: AtomicBool,
    stages_started: AtomicU8,
}

/// A photo being read. Dropping it stops the work.
pub struct PhotoScan {
    reply: Reply<Result<ScannedPhoto, PhotoError>>,
    shared: Arc<Shared>,
}

impl PhotoScan {
    pub fn start(source: Source, wake: Option<Waker>) -> io::Result<Self> {
        let shared = Arc::new(Shared::default());
        let worker = Arc::clone(&shared);
        let progressed = wake.clone();
        let reply = rune::task::spawn_reply("read-photo", wake, move || {
            read(source, |stage| {
                let started = match stage {
                    Stage::FindingGrid => 1,
                    _ => 2,
                };
                if worker.stages_started.swap(started, Ordering::Relaxed) != started
                    && let Some(wake) = &progressed
                {
                    wake();
                }
                if worker.cancelled.load(Ordering::Relaxed) {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            })
        })?;
        Ok(Self { reply, shared })
    }

    pub fn progress(&self) -> Progress {
        match self.shared.stages_started.load(Ordering::Relaxed) {
            0 => Progress::Opening,
            1 => Progress::FindingGrid,
            _ => Progress::ReadingClues,
        }
    }

    /// The result, once.
    pub fn take(&mut self) -> Option<Result<ScannedPhoto, PhotoError>> {
        let finished = self.reply.take()?;
        Some(finished.unwrap_or(Err(PhotoError::Failed)))
    }
}

impl Drop for PhotoScan {
    fn drop(&mut self) {
        self.shared.cancelled.store(true, Ordering::Relaxed);
    }
}

pub struct SavedPhoto {
    pub upright: Image,
    /// Set if the photo was saved without how to turn it, and that is known now.
    pub found_turns: Option<u8>,
}

/// Opens a saved photo on this thread. A backup does not say how to turn its photos, so one from
/// a backup is read again to find out. If that fails, it is shown as it was taken.
pub fn open_saved(photo: Photo) -> Result<SavedPhoto, PhotoError> {
    let turns = photo.quarter_turns;
    let image = decode(photo.bytes.into(), turns.unwrap_or(0))?;
    if turns.is_some() {
        return Ok(SavedPhoto {
            upright: image,
            found_turns: None,
        });
    }
    let (width, height) = (image.width as usize, image.height as usize);
    let go_on = |_| ControlFlow::Continue(());
    let reading = scan(Pixels::Rgba(&image.rgba), width, height, go_on);
    let found_turns = reading.ok().map(|reading| reading.quarter_turns);
    Ok(SavedPhoto {
        upright: image.turned(found_turns.unwrap_or(0)),
        found_turns,
    })
}

/// Decodes and reads a photo on this thread. `check` is asked regularly whether to go on.
pub fn read(
    source: Source,
    mut check: impl FnMut(Stage) -> ControlFlow<()>,
) -> Result<ScannedPhoto, PhotoError> {
    let bytes = source.load()?;
    let media_type = decode::media_type(&bytes).ok_or(PhotoError::NotAnImage)?;
    let image = decode(Arc::clone(&bytes), 0)?;
    // The scanner only asks once it starts, and decoding can take a while.
    if check(Stage::FindingGrid).is_break() {
        return Err(PhotoError::Scan(ScanError::Cancelled));
    }
    let (width, height) = (image.width as usize, image.height as usize);
    let reading = scan(Pixels::Rgba(&image.rgba), width, height, check)?;
    let uncertain = reading.uncertain.iter().map(|&cell| CellIndex::new(cell));
    Ok(ScannedPhoto {
        clues: Board::parse(&reading.digits().map(|digit| digit.to_string()).concat())
            .map_err(|_| PhotoError::Failed)?,
        uncertain: uncertain
            .collect::<Result<_, _>>()
            .map_err(|_| PhotoError::Failed)?,
        upright: image.turned(reading.quarter_turns),
        original: Photo {
            media_type: media_type.into(),
            quarter_turns: Some(reading.quarter_turns),
            bytes: bytes.to_vec(),
        },
    })
}

#[cfg(test)]
mod tests;
