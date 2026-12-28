//! Checking the clues of a new puzzle before it is played. Has no UI types.

use sudoku_core::{
    board::{Board, CellIndex, Digit, peers},
    puzzle::{DraftPuzzle, FinalizedPuzzle},
    record::{AttemptRecord, PuzzleRecord},
};
use sudoku_store::{Result, Store};

use crate::{
    cell::{Cell, Direction, Flag, all_cells, neighbour},
    puzzles,
};

#[derive(Debug)]
pub struct Review {
    draft: DraftPuzzle,
    selected: CellIndex,
}

impl Review {
    /// Starts on the first square to check, or else the first one.
    pub fn new(draft: DraftPuzzle) -> Result<Self> {
        let selected = match draft.record().uncertain.first() {
            Some(&uncertain) => uncertain,
            None => CellIndex::new(0)?,
        };
        Ok(Self { draft, selected })
    }

    pub fn record(&self) -> &PuzzleRecord {
        self.draft.record()
    }

    /// Takes the draft with its new name.
    pub fn rename(&mut self, draft: DraftPuzzle) {
        self.draft = draft;
    }

    pub fn clues(&self) -> &Board {
        &self.draft.record().clues
    }

    pub fn uncertain_count(&self) -> usize {
        self.draft.record().uncertain.len()
    }

    pub fn selected(&self) -> CellIndex {
        self.selected
    }

    pub fn select(&mut self, cell: CellIndex) {
        self.selected = cell;
    }

    pub fn move_selection(&mut self, direction: Direction) {
        self.selected = neighbour(self.selected, direction);
    }

    pub fn cell(&self, index: CellIndex) -> Cell {
        let flag = if self.repeats(index) {
            Some(Flag::Repeated)
        } else if self.draft.record().uncertain.contains(&index) {
            Some(Flag::Uncertain)
        } else {
            None
        };
        Cell {
            flag,
            ..Cell::on(self.clues(), index, self.selected)
        }
    }

    /// Saves the clue before showing it. Entering a square's own clue again clears it.
    pub fn enter(&mut self, value: Digit, store: &Store, now: u64) -> Result<Cell> {
        let cell = self.selected;
        let value = if self.clues().get(cell) == value {
            Digit::EMPTY
        } else {
            value
        };
        let edited = self.draft.with_clue(cell, value, now)?;
        store.save_puzzle(edited.record(), self.draft.record().revision)?;
        self.draft = edited;
        Ok(self.cell(cell))
    }

    /// Saves the puzzle with its first attempt, or says why it cannot be played yet.
    pub fn finish(&self, store: &Store, now: u64) -> Result<(FinalizedPuzzle, AttemptRecord)> {
        puzzles::finish_review(store, &self.draft, now)
    }

    /// The first square that needs a change before the puzzle can be played.
    pub fn first_repeat(&self) -> Option<CellIndex> {
        all_cells().find(|&cell| self.repeats(cell))
    }

    fn repeats(&self, cell: CellIndex) -> bool {
        let clues = self.clues();
        let value = clues.get(cell);
        value != Digit::EMPTY
            && all_cells()
                .any(|other| other != cell && peers(cell, other) && clues.get(other) == value)
    }
}

#[cfg(test)]
mod tests {
    use sudoku_core::error::Error;
    use sudoku_store::StoreError;

    use super::*;

    const CLUES: &str =
        "530070000600195000098000060800060003400803001700020006060000280000419005000080079";

    fn index(cell: usize) -> CellIndex {
        CellIndex::new(cell).unwrap()
    }

    fn digit(value: u8) -> Digit {
        Digit::new(value).unwrap()
    }

    fn review(store: &Store) -> Review {
        let draft = puzzles::create_blank(store, 1).unwrap();
        let record = PuzzleRecord {
            clues: Board::parse(CLUES).unwrap(),
            uncertain: vec![index(4), index(12)],
            revision: 1,
            ..draft.record().clone()
        };
        store.save_puzzle(&record, 0).unwrap();
        Review::new(DraftPuzzle::from_record(record).unwrap()).unwrap()
    }

    #[test]
    fn starts_on_the_first_uncertain_square_and_settles_it() {
        let store = Store::in_memory().unwrap();
        let mut review = review(&store);
        assert_eq!(review.selected(), index(4));
        assert_eq!(review.cell(index(4)).flag, Some(Flag::Uncertain));
        let cell = review.enter(digit(4), &store, 2).unwrap();
        assert_eq!((cell.value, cell.flag), (digit(4), None));
        assert_eq!(review.uncertain_count(), 1);
        let saved = store.puzzle(&review.draft.record().id).unwrap();
        assert_eq!(&saved, review.draft.record());
    }

    #[test]
    fn entering_the_same_clue_clears_it() {
        let store = Store::in_memory().unwrap();
        let mut review = review(&store);
        assert_eq!(
            review.enter(digit(7), &store, 2).unwrap().value,
            Digit::EMPTY
        );
    }

    #[test]
    fn marks_every_clue_that_repeats() {
        let store = Store::in_memory().unwrap();
        let mut review = review(&store);
        assert_eq!(review.first_repeat(), None);
        review.select(index(8));
        review.enter(digit(5), &store, 2).unwrap();
        assert_eq!(review.first_repeat(), Some(index(0)));
        assert_eq!(review.cell(index(8)).flag, Some(Flag::Repeated));
        let refused = review.finish(&store, 3);
        assert!(matches!(refused, Err(StoreError::Rules(Error::NoSolution))));
    }

    #[test]
    fn a_clue_that_cannot_be_saved_is_not_shown() {
        let store = Store::in_memory().unwrap();
        let mut review = review(&store);
        let mut elsewhere = Review::new(review.draft.clone()).unwrap();
        elsewhere.enter(digit(1), &store, 2).unwrap();
        let refused = review.enter(digit(2), &store, 3);
        assert!(matches!(refused, Err(StoreError::Changed)));
        assert_eq!(review.cell(index(4)).value, digit(7));
    }

    #[test]
    fn finishing_saves_the_puzzle_with_an_attempt() {
        let store = Store::in_memory().unwrap();
        let review = review(&store);
        let (puzzle, attempt) = review.finish(&store, 3).unwrap();
        assert_eq!(&store.puzzle(puzzle.id()).unwrap(), puzzle.record());
        assert_eq!(store.attempt(&attempt.id).unwrap(), attempt);
    }
}
