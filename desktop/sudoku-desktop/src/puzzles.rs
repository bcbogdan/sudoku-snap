//! Making puzzles and attempts and saving them. Has no UI types.

use sudoku_core::{
    board::Board,
    difficulty::Difficulty,
    puzzle::{DraftPuzzle, FinalizedPuzzle},
    record::{AttemptRecord, PuzzleRecord},
    session::Session,
    sharing::{SharedPuzzle, normalize_name},
};
use sudoku_store::{Result, Store};
use uuid::Uuid;

use crate::photo::ScannedPhoto;

const ADJECTIVES: [&str; 8] = [
    "Quiet", "Amber", "Misty", "Silver", "Golden", "Gentle", "Brisk", "Hidden",
];
const NOUNS: [&str; 8] = [
    "Meadow", "Maple", "Harbor", "Orchid", "Willow", "Cove", "Summit", "Fern",
];

pub fn difficulty_label(difficulty: Difficulty) -> &'static str {
    match difficulty {
        Difficulty::Easy => "Easy",
        Difficulty::Medium => "Medium",
        Difficulty::Hard => "Hard",
        Difficulty::Expert => "Expert",
    }
}

pub fn difficulty_description(difficulty: Difficulty) -> &'static str {
    match difficulty {
        Difficulty::Easy => "Scan rows, columns and boxes to find where each number goes.",
        Difficulty::Medium => "Also work out which numbers can still fit a square.",
        Difficulty::Hard => "Pencil notes needed: look for pairs and triples.",
        Difficulty::Expert => "Look for advanced patterns. You never have to guess.",
    }
}

pub fn random_seed() -> u64 {
    Uuid::new_v4().as_u64_pair().0
}

/// A backup can bring a puzzle whose name or dates break the rules for new ones, and the web app
/// still opens it. The repaired record is saved with the player's next change to it.
fn repaired(record: PuzzleRecord) -> PuzzleRecord {
    let shortest: String = record.name.chars().take(40).collect();
    let mut uncertain = Vec::new();
    for &cell in &record.uncertain {
        if !uncertain.contains(&cell) {
            uncertain.push(cell);
        }
    }
    PuzzleRecord {
        name: normalize_name(&record.name)
            .or_else(|_| normalize_name(&shortest))
            .unwrap_or_else(|_| "Untitled puzzle".into()),
        updated_at: record.updated_at.max(record.created_at),
        uncertain,
        ..record
    }
}

pub fn draft(record: PuzzleRecord) -> Result<DraftPuzzle> {
    Ok(DraftPuzzle::from_record(repaired(record))?)
}

pub fn finalized(record: PuzzleRecord) -> Result<FinalizedPuzzle> {
    Ok(FinalizedPuzzle::from_record(repaired(record))?)
}

/// Saves the name, unless someone else changed the puzzle since `record` was read.
pub fn rename(store: &Store, record: &PuzzleRecord, name: &str, now: u64) -> Result<PuzzleRecord> {
    let revision = record.revision;
    let renamed = PuzzleRecord {
        name: normalize_name(name)?,
        updated_at: now.max(record.updated_at),
        revision: revision + 1,
        ..record.clone()
    };
    store.save_puzzle(&renamed, revision)?;
    Ok(renamed)
}

/// Saves a shared puzzle as a draft, or finds the one the same link made before.
pub fn import_shared(store: &Store, shared: SharedPuzzle, now: u64) -> Result<String> {
    let draft = DraftPuzzle::new(new_id(), &shared.name, shared.clues, now)?;
    let record = PuzzleRecord {
        share_key: Some(shared.share_key),
        ..draft.record().clone()
    };
    store.import_shared(&record, &shared.legacy_share_key)
}

/// An empty board to type clues into.
pub fn create_blank(store: &Store, now: u64) -> Result<DraftPuzzle> {
    let draft = DraftPuzzle::new(new_id(), &random_name(), Board::default(), now)?;
    store.add_puzzle(draft.record(), None)?;
    Ok(draft)
}

pub fn create_from_photo(store: &Store, photo: &ScannedPhoto, now: u64) -> Result<DraftPuzzle> {
    let draft = DraftPuzzle::new(new_id(), &random_name(), photo.clues.clone(), now)?;
    let draft = DraftPuzzle::from_record(PuzzleRecord {
        uncertain: photo.uncertain.clone(),
        ..draft.record().clone()
    })?;
    store.add_puzzle(draft.record(), Some(&photo.original))?;
    Ok(draft)
}

/// Saves a generated puzzle together with its first attempt.
pub fn create_game(
    store: &Store,
    clues: Board,
    difficulty: Difficulty,
    now: u64,
) -> Result<(FinalizedPuzzle, AttemptRecord)> {
    let name = format!("{} · {}", difficulty_label(difficulty), random_name());
    let puzzle = DraftPuzzle::new(new_id(), &name, clues, now)?.finalize(now)?;
    let attempt = new_attempt(&puzzle, now)?;
    store.add_game(puzzle.record(), &attempt)?;
    Ok((puzzle, attempt))
}

/// Checks the clues and, if they make a puzzle, saves them with a first attempt.
pub fn finish_review(
    store: &Store,
    draft: &DraftPuzzle,
    now: u64,
) -> Result<(FinalizedPuzzle, AttemptRecord)> {
    let puzzle = draft.finalize(now)?;
    let attempt = new_attempt(&puzzle, now)?;
    store.finish_review(puzzle.record(), draft.record().revision, &attempt)?;
    Ok((puzzle, attempt))
}

pub fn start_attempt(store: &Store, puzzle: &FinalizedPuzzle, now: u64) -> Result<AttemptRecord> {
    let attempt = new_attempt(puzzle, now)?;
    store.add_attempt(&attempt)?;
    Ok(attempt)
}

fn new_attempt(puzzle: &FinalizedPuzzle, now: u64) -> Result<AttemptRecord> {
    Ok(Session::new(new_id(), puzzle, now)?.record().clone())
}

fn new_id() -> String {
    Uuid::new_v4().to_string()
}

fn random_name() -> String {
    let random = Uuid::new_v4();
    let [first, second, third, fourth, ..] = *random.as_bytes();
    let pick = |words: [&'static str; 8], byte: u8| words[usize::from(byte) % words.len()];
    let suffix = u16::from_be_bytes([third, fourth]);
    format!(
        "{} {} {suffix:04X}",
        pick(ADJECTIVES, first),
        pick(NOUNS, second)
    )
}

#[cfg(test)]
mod tests {
    use sudoku_core::{board::CellIndex, record::PuzzleStatus};

    use super::*;

    const CLUES: &str =
        "530070000600195000098000060800060003400803001700020006060000280000419005000080079";

    #[test]
    fn a_puzzle_with_an_odd_name_or_dates_still_opens() {
        let cell = CellIndex::new(3).unwrap();
        let odd = |name: &str, status| PuzzleRecord {
            id: "p".into(),
            name: name.into(),
            created_at: 9,
            updated_at: 1,
            clues: Board::parse(CLUES).unwrap(),
            status,
            uncertain: vec![cell, cell],
            revision: 4,
            share_key: None,
        };
        for (name, shown) in [
            ("  Two   spaces ", "Two spaces".to_owned()),
            ("\u{a0}", "Untitled puzzle".to_owned()),
            (&"é".repeat(200), "é".repeat(40)),
            ("Fine", "Fine".to_owned()),
        ] {
            let ready = finalized(odd(name, PuzzleStatus::Ready)).unwrap();
            assert_eq!(ready.record().name, shown);
            let draft = draft(odd(name, PuzzleStatus::Draft)).unwrap();
            assert_eq!(draft.record().uncertain, [cell]);
        }
    }

    #[test]
    fn a_rename_is_refused_if_the_puzzle_changed_meanwhile() {
        let store = Store::in_memory().unwrap();
        let draft = create_blank(&store, 1).unwrap();
        let renamed = rename(&store, draft.record(), "  My   puzzle ", 5).unwrap();
        assert_eq!((renamed.name.as_str(), renamed.revision), ("My puzzle", 1));
        assert_eq!(store.puzzle(&renamed.id).unwrap(), renamed);
        assert!(rename(&store, draft.record(), "Other", 6).is_err());
        assert!(rename(&store, &renamed, "   ", 6).is_err());
        assert!(rename(&store, &renamed, &"a".repeat(81), 6).is_err());
        assert_eq!(store.puzzle(&renamed.id).unwrap(), renamed);
    }
}
