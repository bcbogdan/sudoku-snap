//! Decides what restoring does to a collection that may already hold some of the records.
//!
//! Nothing on the device is ever replaced or removed. A record is added, already there, or,
//! when something else has its ID, added beside it. The one change to an existing record is
//! adding later moves to an attempt whose own moves are the start of the saved one.
use std::collections::HashMap;

use serde::Serialize;

use super::read::Contents;
use crate::{
    record::{AttemptRecord, MoveKind, MoveRecord, PuzzleRecord, PuzzleStatus},
    time,
};

/// What the device has under an ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Local<'a, T> {
    Missing,
    /// Something is there, but it is too damaged to compare.
    Unreadable,
    Saved(&'a T),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Placement<T> {
    /// Save this. Nothing has its ID.
    Add(T),
    /// Save the moves the device does not have yet, and this record's other fields.
    Extend(T),
    /// The device already has it, or a later state of it.
    Keep,
    /// Something else has this ID. Look up this one instead and ask again.
    LookUp(String),
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub puzzles_added: usize,
    /// Added beside a puzzle that has since got other clues.
    pub puzzles_beside: usize,
    pub puzzles_present: usize,
    /// Of those present, the ones the device has under another name. Its name stays.
    pub puzzles_renamed: usize,
    pub attempts_added: usize,
    /// Added beside an attempt that continued differently.
    pub attempts_beside: usize,
    pub attempts_extended: usize,
    pub attempts_present: usize,
}
impl Summary {
    pub fn changes_nothing(&self) -> bool {
        self.puzzles_added
            + self.puzzles_beside
            + self.attempts_added
            + self.attempts_beside
            + self.attempts_extended
            == 0
    }
}

/// An attempt this plan has already placed. The device may not show it yet.
struct Placed {
    index: usize,
    active_ms: Option<u64>,
    last_active_end: Option<u64>,
}

/// Place every puzzle in order, then every attempt in order, each starting from its own ID.
/// Doing that once without saving gives the summary to show before restoring. Do it again
/// inside the transaction that saves, because the device may have changed in between.
#[derive(Default)]
pub struct RestorePlan {
    summary: Summary,
    /// Where each puzzle in the backup ended up.
    puzzle_ids: Vec<String>,
    puzzles: HashMap<String, usize>,
    attempts: HashMap<String, Placed>,
}

impl RestorePlan {
    pub fn summary(&self) -> Summary {
        self.summary
    }

    /// Call for `index` 0, 1, 2 and so on. `id` is the record's own, or the one from `LookUp`.
    pub fn puzzle(
        &mut self,
        contents: &Contents,
        index: usize,
        id: &str,
        local: Local<PuzzleRecord>,
    ) -> Placement<PuzzleRecord> {
        let saved = &contents.puzzles[index].record;
        let placed = self
            .puzzles
            .get(id)
            .map(|&earlier| &contents.puzzles[earlier].record);
        match placed.map_or(local, Local::Saved) {
            Local::Missing => {
                if id == saved.id {
                    self.summary.puzzles_added += 1;
                } else {
                    self.summary.puzzles_beside += 1;
                }
                self.puzzles.insert(id.to_owned(), index);
                self.puzzle_ids.push(id.to_owned());
                Placement::Add(PuzzleRecord {
                    id: id.to_owned(),
                    ..saved.clone()
                })
            }
            Local::Saved(local) if holds(local, saved) => {
                self.summary.puzzles_present += 1;
                self.summary.puzzles_renamed += usize::from(local.name != saved.name);
                self.puzzle_ids.push(id.to_owned());
                Placement::Keep
            }
            Local::Saved(_) | Local::Unreadable => {
                let ready = u8::from(saved.status == PuzzleStatus::Ready);
                let mut hash = Hash::new(id);
                hash.add(saved.clues.cells());
                hash.add(&[ready]);
                Placement::LookUp(hash.id())
            }
        }
    }

    /// Call after every puzzle, for `index` 0, 1, 2 and so on.
    pub fn attempt(
        &mut self,
        contents: &Contents,
        index: usize,
        id: &str,
        local: Local<AttemptRecord>,
    ) -> Placement<AttemptRecord> {
        let mut saved = contents.attempt(index);
        let beside = id != saved.id;
        id.clone_into(&mut saved.id);
        saved
            .puzzle_id
            .clone_from(&self.puzzle_ids[contents.puzzle_of(index)]);

        let placed = self.attempts.get(id).map(|placed| AttemptRecord {
            id: id.to_owned(),
            puzzle_id: self.puzzle_ids[contents.puzzle_of(placed.index)].clone(),
            active_ms: placed.active_ms,
            last_active_end: placed.last_active_end,
            ..contents.attempt(placed.index)
        });
        let local = match placed.as_ref().map_or(local, Local::Saved) {
            Local::Saved(local) => local,
            Local::Missing => {
                if beside {
                    self.summary.attempts_beside += 1;
                } else {
                    self.summary.attempts_added += 1;
                }
                self.place(index, &saved);
                return Placement::Add(saved);
            }
            Local::Unreadable => return Placement::LookUp(id_beside(&saved, 0)),
        };
        if !same_start(local, &saved) {
            return Placement::LookUp(id_beside(&saved, 0));
        }
        let shared = local
            .moves
            .iter()
            .zip(&saved.moves)
            .take_while(|(local, saved)| local == saved)
            .count();
        let continues = contents.attempt_is_whole(index)
            && shared == local.moves.len()
            && local.completed_at.is_none();
        if continues && (saved.moves.len() > shared || active_ms(&saved) > active_ms(local)) {
            if saved.completed_at.is_none() {
                keep_longer_time(&mut saved, local);
            }
            self.summary.attempts_extended += 1;
            self.place(index, &saved);
            Placement::Extend(saved)
        } else if shared == saved.moves.len() {
            self.summary.attempts_present += 1;
            Placement::Keep
        } else {
            Placement::LookUp(id_beside(&saved, shared + 1))
        }
    }

    fn place(&mut self, index: usize, saved: &AttemptRecord) {
        let placed = Placed {
            index,
            active_ms: saved.active_ms,
            last_active_end: saved.last_active_end,
        };
        self.attempts.insert(saved.id.clone(), placed);
    }
}

/// True if attempts on the saved puzzle can go with the device's one. A draft cannot have
/// attempts, so a puzzle still being reviewed here never stands in for a confirmed one.
fn holds(local: &PuzzleRecord, saved: &PuzzleRecord) -> bool {
    local.clues == saved.clues
        && (local.status == PuzzleStatus::Ready || saved.status == PuzzleStatus::Draft)
}
fn same_start(local: &AttemptRecord, saved: &AttemptRecord) -> bool {
    local.puzzle_id == saved.puzzle_id
        && local.started_at == saved.started_at
        && local.initial == saved.initial
}
fn active_ms(record: &AttemptRecord) -> u64 {
    record
        .duration_ms
        .or(record.active_ms)
        .or_else(|| record.moves.last().map(|last| last.elapsed_ms))
        .unwrap_or(0)
}
fn keep_longer_time(saved: &mut AttemptRecord, local: &AttemptRecord) {
    if saved.active_ms.is_none() && local.active_ms.is_none() {
        return;
    }
    let longest = active_ms(saved).max(active_ms(local));
    // A damaged local record can hold a time no valid one may have.
    saved.active_ms = Some(longest.min(time::MAX_SAFE_INTEGER));
    saved.last_active_end = saved.last_active_end.max(local.last_active_end);
}

/// Depends on the first move that differs and not on later ones. A newer backup of the same
/// continuation then finds the attempt added earlier and extends it, instead of adding more.
fn id_beside(saved: &AttemptRecord, through: usize) -> String {
    let mut hash = Hash::new(&saved.id);
    hash.add(&(saved.puzzle_id.len() as u64).to_le_bytes());
    hash.add(saved.puzzle_id.as_bytes());
    hash.add(&saved.started_at.to_le_bytes());
    hash.add(saved.initial.board.cells());
    for MoveRecord {
        cell,
        kind,
        value,
        at,
        elapsed_ms,
        ..
    } in &saved.moves[..through]
    {
        let kind = match kind {
            MoveKind::Entry => 0,
            MoveKind::Note => 1,
            MoveKind::Undo => 2,
        };
        hash.add(&[kind, cell.get() as u8, value.get()]);
        hash.add(&at.to_le_bytes());
        hash.add(&elapsed_ms.to_le_bytes());
    }
    hash.id()
}

/// 128-bit FNV-1a. The core has no randomness, and a repeated restore must reach the same ID.
/// A forged collision gains nothing, since whatever has the ID is compared as usual.
struct Hash(u128);
impl Hash {
    fn new(id: &str) -> Self {
        let mut hash = Self(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d);
        hash.add(&(id.len() as u64).to_le_bytes());
        hash.add(id.as_bytes());
        hash
    }
    fn add(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 ^= u128::from(*byte);
            self.0 = self
                .0
                .wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
        }
    }
    /// Shaped like the apps' own IDs, with the UUID version reserved for custom content.
    fn id(&self) -> String {
        let bits = self.0 & !(0xf000_c000_u128 << 48) | (0x8000_8000_u128 << 48);
        let hex = format!("{bits:032x}");
        format!(
            "{}-{}-{}-{}-{}",
            &hex[..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..]
        )
    }
}
