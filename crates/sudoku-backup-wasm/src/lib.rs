//! Browser binding for backups, downloaded only when a player makes or restores one.
//! Records cross as JSON one at a time, and photos one at a time as bytes.

use serde::{Serialize, de::DeserializeOwned};
use sudoku_core::{
    backup::{self, Contents, Local, Placement, Reader, RestorePlan, Writer},
    time::MAX_SAFE_INTEGER,
};
use wasm_bindgen::prelude::*;

type Result<T> = std::result::Result<T, JsError>;

#[wasm_bindgen]
#[derive(Clone, Copy)]
pub enum Kept {
    Whole,
    AsSaved,
    Unreadable,
}
impl From<backup::Kept> for Kept {
    fn from(kept: backup::Kept) -> Self {
        match kept {
            backup::Kept::Whole => Self::Whole,
            backup::Kept::AsSaved => Self::AsSaved,
            backup::Kept::Unreadable => Self::Unreadable,
        }
    }
}

/// Collects the file's bytes until `take`. Call `take` before each photo's own bytes.
#[wasm_bindgen]
pub struct BackupWriter {
    inner: Writer,
    bytes: Vec<u8>,
}
#[wasm_bindgen]
impl BackupWriter {
    #[wasm_bindgen(constructor)]
    pub fn new(created_at: f64) -> Result<BackupWriter> {
        let (inner, bytes) = Writer::start(created_at as u64)?;
        Ok(Self { inner, bytes })
    }
    #[wasm_bindgen(js_name = addPuzzle)]
    pub fn add_puzzle(&mut self, id: &str, json: &str) -> Result<Kept> {
        let (bytes, kept) = self.inner.saved_puzzle(id, json)?;
        self.bytes.extend(bytes);
        Ok(kept.into())
    }
    #[wasm_bindgen(js_name = addAttempt)]
    pub fn add_attempt(&mut self, id: &str, json: &str) -> Result<Kept> {
        let (bytes, kept) = self.inner.saved_attempt(id, json)?;
        self.bytes.extend(bytes);
        Ok(kept.into())
    }
    /// Returns everything that goes before the photo. What follows it is in the next `take`.
    #[wasm_bindgen(js_name = addPhoto)]
    pub fn add_photo(
        &mut self,
        puzzle_id: &str,
        media_type: &str,
        photo: &[u8],
    ) -> Result<Vec<u8>> {
        let block = self.inner.photo(puzzle_id, media_type, photo)?;
        self.bytes.extend(block.before);
        Ok(std::mem::replace(&mut self.bytes, block.after.to_vec()))
    }
    pub fn finish(self) -> Result<Vec<u8>> {
        let mut bytes = self.bytes;
        bytes.extend(self.inner.finish()?.0);
        Ok(bytes)
    }
}

#[wasm_bindgen]
pub struct BackupReader(Reader);
#[wasm_bindgen]
impl BackupReader {
    #[wasm_bindgen(constructor)]
    pub fn new(length: f64) -> BackupReader {
        Self(Reader::new(length as u64))
    }
    /// How many bytes `supply` expects next, or undefined at the end of the backup.
    pub fn needs(&self) -> Option<usize> {
        self.0.needs()
    }
    pub fn supply(&mut self, bytes: &[u8]) -> Result<()> {
        Ok(self.0.supply(bytes)?)
    }
    pub fn finish(self) -> Result<BackupContents> {
        Ok(BackupContents {
            contents: self.0.finish()?,
            plan: RestorePlan::default(),
        })
    }
}

/// The part of the file to read again for a photo.
#[wasm_bindgen]
pub struct PhotoRange {
    pub offset: f64,
    pub length: usize,
}

#[wasm_bindgen]
pub struct BackupContents {
    contents: Contents,
    plan: RestorePlan,
}
#[wasm_bindgen]
impl BackupContents {
    #[wasm_bindgen(getter, js_name = createdAt)]
    pub fn created_at(&self) -> f64 {
        self.contents.created_at.min(MAX_SAFE_INTEGER) as f64
    }
    #[wasm_bindgen(getter, js_name = puzzleCount)]
    pub fn puzzle_count(&self) -> usize {
        self.contents.puzzles.len()
    }
    #[wasm_bindgen(getter, js_name = attemptCount)]
    pub fn attempt_count(&self) -> usize {
        self.contents.attempt_count()
    }
    /// Attempts that were already damaged when they were backed up.
    #[wasm_bindgen(getter, js_name = damagedCount)]
    pub fn damaged_count(&self) -> usize {
        (0..self.contents.attempt_count())
            .filter(|&index| !self.contents.attempt_is_whole(index))
            .count()
    }
    #[wasm_bindgen(getter, js_name = unreadableCount)]
    pub fn unreadable_count(&self) -> usize {
        self.contents.counts.unreadable
    }
    #[wasm_bindgen(js_name = puzzleId)]
    pub fn puzzle_id(&self, index: usize) -> String {
        self.contents.puzzles[index].record.id.clone()
    }
    #[wasm_bindgen(js_name = attemptId)]
    pub fn attempt_id(&self, index: usize) -> String {
        self.contents.attempt_id(index).to_owned()
    }

    #[wasm_bindgen(js_name = photoRange)]
    pub fn photo_range(&self, index: usize) -> Option<PhotoRange> {
        let photo = self.contents.puzzles[index].photo.as_ref()?;
        Some(PhotoRange {
            offset: photo.offset as f64,
            length: photo.length,
        })
    }
    #[wasm_bindgen(js_name = photoType)]
    pub fn photo_type(&self, index: usize) -> Option<String> {
        let photo = self.contents.puzzles[index].photo.as_ref()?;
        Some(photo.media_type.to_owned())
    }
    /// Returns the photo in the bytes of its range, or fails if the file changed.
    #[wasm_bindgen(js_name = openPhoto)]
    pub fn open_photo(&self, index: usize, range: &[u8]) -> Result<Vec<u8>> {
        let photo = self.contents.puzzles[index].photo.as_ref();
        let photo = photo.ok_or_else(|| JsError::new("This puzzle has no photo."))?;
        Ok(photo.open(range)?.to_vec())
    }

    /// Forgets earlier placements. Place every puzzle, then every attempt, in order.
    #[wasm_bindgen(js_name = startPlan)]
    pub fn start_plan(&mut self) {
        self.plan = RestorePlan::default();
    }
    /// `local` is the JSON saved on this device under `id`, or undefined if there is none.
    #[wasm_bindgen(js_name = placePuzzle)]
    pub fn place_puzzle(
        &mut self,
        index: usize,
        id: &str,
        local: Option<String>,
    ) -> Result<String> {
        with_local(local, |local| {
            self.plan.puzzle(&self.contents, index, id, local)
        })
    }
    #[wasm_bindgen(js_name = placeAttempt)]
    pub fn place_attempt(
        &mut self,
        index: usize,
        id: &str,
        local: Option<String>,
    ) -> Result<String> {
        with_local(local, |local| {
            self.plan.attempt(&self.contents, index, id, local)
        })
    }
    pub fn summary(&self) -> Result<String> {
        Ok(serde_json::to_string(&self.plan.summary())?)
    }
}

/// Mirrors `Placement` in `lib/backup-restore.ts`.
#[derive(Serialize)]
#[serde(tag = "action", content = "value", rename_all = "camelCase")]
enum Placed<T> {
    Add(T),
    Extend(T),
    Keep,
    LookUp(String),
}

fn with_local<T: DeserializeOwned + Serialize>(
    json: Option<String>,
    place: impl FnOnce(Local<T>) -> Placement<T>,
) -> Result<String> {
    let parsed = json.map(|json| serde_json::from_str::<T>(&json));
    let placement = place(match &parsed {
        None => Local::Missing,
        Some(Ok(record)) => Local::Saved(record),
        Some(Err(_)) => Local::Unreadable,
    });
    Ok(serde_json::to_string(&match placement {
        Placement::Add(record) => Placed::Add(record),
        Placement::Extend(record) => Placed::Extend(record),
        Placement::Keep => Placed::Keep,
        Placement::LookUp(id) => Placed::LookUp(id),
    })?)
}
