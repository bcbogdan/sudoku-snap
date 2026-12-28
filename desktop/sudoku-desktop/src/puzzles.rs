//! Making puzzles and attempts and saving them. Has no UI types.

use sudoku_core::{
    board::Board,
    difficulty::Difficulty,
    puzzle::{DraftPuzzle, FinalizedPuzzle},
    record::{AttemptRecord, PuzzleRecord},
    session::Session,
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
