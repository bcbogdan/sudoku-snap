use std::cell::Cell as Switch;

use super::{store::Prepare, *};
use crate::cell::{CELLS, SIDE, remaining};
use sudoku_core::{
    board::{Board, NoteSet},
    puzzle::DraftPuzzle,
    session::{Candidate, SavedTiming},
    time::ActiveInterval,
};
use sudoku_store::Store;

const START: u64 = 1_000_000;
const CLUES: &str =
    "530070000600195000098000060800060003400803001700020006060000280000419005000080079";

struct FlakyStore {
    inner: Store,
    failing: Switch<bool>,
    time_saves: Switch<u32>,
}

impl FlakyStore {
    fn check(&self) -> Result<()> {
        if self.failing.get() {
            Err(StoreError::Full)
        } else {
            Ok(())
        }
    }
}

impl AttemptStore for FlakyStore {
    fn record(&self, attempt_id: &str, revision: u64, prepare: Prepare) -> Result<Candidate> {
        self.check()?;
        self.inner.record(attempt_id, revision, prepare)
    }

    fn add_time(&self, attempt_id: &str, interval: ActiveInterval) -> Result<Option<SavedTiming>> {
        self.check()?;
        self.time_saves.set(self.time_saves.get() + 1);
        self.inner.add_time(attempt_id, interval)
    }
}

fn puzzle() -> FinalizedPuzzle {
    let clues = Board::parse(CLUES).unwrap();
    let draft = DraftPuzzle::new("puzzle".into(), "Quiet Meadow", clues, START).unwrap();
    draft.finalize(START).unwrap()
}

fn game() -> Game<FlakyStore> {
    let store = FlakyStore {
        inner: Store::in_memory().unwrap(),
        failing: Switch::new(false),
        time_saves: Switch::new(0),
    };
    let session = Session::new("attempt".into(), &puzzle(), START).unwrap();
    store
        .inner
        .add_game(puzzle().record(), session.record())
        .unwrap();
    Game::resume(puzzle(), session.record().clone(), Rc::new(store)).unwrap()
}

fn saved(game: &Game<FlakyStore>) -> AttemptRecord {
    game.store.inner.attempt("attempt").unwrap()
}

fn digit(value: u8) -> Digit {
    Digit::new(value).unwrap()
}

fn index(row: usize, column: usize) -> CellIndex {
    CellIndex::new((row - 1) * SIDE + column - 1).unwrap()
}

fn selected(game: &Game<FlakyStore>) -> Cell {
    game.cell(game.selected())
}

fn solve(game: &mut Game<FlakyStore>) -> Event {
    let mut last = Event::Unchanged;
    for cell in 0..CELLS {
        let cell = CellIndex::new(cell).unwrap();
        if game.cell(cell).value == Digit::EMPTY {
            game.select(cell);
            last = game
                .enter(game.puzzle.solution().get(cell), START + 5_000)
                .unwrap();
        }
    }
    last
}

#[test]
fn starts_on_the_first_empty_cell() {
    assert_eq!(game().selected(), index(1, 3));
}

#[test]
fn a_correct_digit_is_entered_and_the_same_digit_clears_it() {
    let mut game = game();
    let event = game.enter(digit(4), START).unwrap();
    assert_eq!(event.to_string(), "4 entered.");
    assert_eq!(selected(&game).value, digit(4));
    assert_eq!(game.mistakes(), 0);

    assert_eq!(
        game.enter(digit(4), START).unwrap(),
        Event::Erased(index(1, 3))
    );
    assert_eq!(selected(&game).value, Digit::EMPTY);
}

#[test]
fn a_wrong_digit_counts_and_is_marked_only_while_checking() {
    let mut game = game();
    let event = game.enter(digit(1), START).unwrap();
    assert_eq!(event.to_string(), "1 entered. Incorrect number.");
    assert_eq!(selected(&game).flag, Some(Flag::Incorrect));
    assert_eq!(game.mistakes(), 1);

    assert_eq!(game.set_check(false), Event::Check(false));
    assert_eq!(selected(&game).flag, None);
    game.enter(digit(2), START).unwrap();
    assert_eq!(game.mistakes(), 1);
}

#[test]
fn given_cells_do_not_change() {
    let mut game = game();
    game.select(index(1, 1));
    assert_eq!(
        game.enter(digit(9), START).unwrap(),
        Event::GivenCell(index(1, 1))
    );
    assert_eq!(game.erase(START).unwrap(), Event::GivenCell(index(1, 1)));
    assert_eq!(selected(&game).value, digit(5));
    assert!(!game.can_undo());
}

#[test]
fn notes_toggle_and_a_digit_replaces_them() {
    let mut game = game();
    game.toggle_notes_mode();
    game.enter(digit(4), START).unwrap();
    let added = game.enter(digit(1), START).unwrap();
    assert_eq!(
        added,
        Event::Note {
            value: digit(1),
            added: true
        }
    );
    assert_eq!(
        selected(&game).to_string(),
        "Row 1, column 3, empty, pencil notes 1 4"
    );
    let removed = game.enter(digit(1), START).unwrap();
    assert_eq!(removed.to_string(), "Pencil note 1 removed.");

    game.toggle_notes_mode();
    game.enter(digit(4), START).unwrap();
    assert_eq!(selected(&game).notes, NoteSet::default());

    game.toggle_notes_mode();
    assert_eq!(game.enter(digit(2), START).unwrap(), Event::Unchanged);
}

#[test]
fn erase_clears_notes_and_digits() {
    let mut game = game();
    assert_eq!(game.erase(START).unwrap(), Event::Unchanged);
    game.toggle_notes_mode();
    game.enter(digit(4), START).unwrap();
    assert_eq!(game.erase(START).unwrap(), Event::Erased(index(1, 3)));
    assert_eq!(selected(&game).notes, NoteSet::default());
}

#[test]
fn undo_restores_the_cell_and_selects_it() {
    let mut game = game();
    game.enter(digit(1), START).unwrap();
    game.enter(digit(4), START).unwrap();
    game.select(index(9, 1));
    let event = game.undo(START).unwrap();
    assert_eq!(
        event.to_string(),
        "Move undone. Row 1, column 3, 1, incorrect number."
    );
    assert_eq!(game.selected(), index(1, 3));
    game.undo(START).unwrap();
    assert_eq!(game.undo(START).unwrap(), Event::NothingToUndo);
}

#[test]
fn selection_stops_at_the_edges() {
    let mut game = game();
    game.select(index(1, 9));
    for (direction, expected) in [
        (Direction::Right, index(1, 9)),
        (Direction::Up, index(1, 9)),
        (Direction::Down, index(2, 9)),
        (Direction::Left, index(2, 8)),
    ] {
        game.move_selection(direction);
        assert_eq!(game.selected(), expected);
    }
}

#[test]
fn completion_locks_the_game() {
    let mut game = game();
    game.set_focused(true, START).unwrap();
    let event = solve(&mut game);
    assert_eq!(
        event.to_string(),
        "Completed in 00:00:05. This attempt is locked."
    );
    assert!(game.completed());
    assert!(!game.timer_running());
    assert_eq!(game.enter(digit(1), START).unwrap(), Event::Locked);
    assert_eq!(game.undo(START).unwrap(), Event::Locked);
    game.tick(START + 60_000).unwrap();
    assert_eq!(game.elapsed_ms(), 5_000);
    assert_eq!(saved(&game).duration_ms, Some(5_000));
}

#[test]
fn the_timer_counts_only_focused_time() {
    let mut game = game();
    game.tick(START + 1_000).unwrap();
    assert_eq!(game.elapsed_ms(), 0);
    game.set_focused(true, START + 1_000).unwrap();
    game.tick(START + 2_000).unwrap();
    game.set_focused(false, START + 2_500).unwrap();
    game.tick(START + 9_000).unwrap();
    game.set_focused(true, START + 9_000).unwrap();
    game.tick(START + 9_100).unwrap();
    assert_eq!(game.elapsed_ms(), 1_600);
}

#[test]
fn unreported_sleep_is_not_play_time() {
    let mut game = game();
    game.set_focused(true, START).unwrap();
    game.tick(START + 1_000).unwrap();
    let woke = START + 8 * 3_600_000;
    game.tick(woke).unwrap();
    game.tick(woke + 1_000).unwrap();
    assert_eq!(game.elapsed_ms(), 2_000);
}

#[test]
fn reported_sleep_and_lock_pause_until_both_end() {
    let mut game = game();
    game.set_focused(true, START).unwrap();
    game.set_suspended(Suspension::Locked, true, START + 1_000)
        .unwrap();
    game.set_suspended(Suspension::Asleep, true, START + 2_000)
        .unwrap();
    game.set_suspended(Suspension::Asleep, false, START + 3_000)
        .unwrap();
    assert!(!game.timer_running());
    game.set_suspended(Suspension::Locked, false, START + 4_000)
        .unwrap();
    game.tick(START + 5_000).unwrap();
    assert_eq!(game.elapsed_ms(), 2_000);
}

#[test]
fn a_failed_save_changes_nothing_and_loses_no_time() {
    let mut game = game();
    game.set_focused(true, START).unwrap();
    game.store.failing.set(true);
    let error = game.enter(digit(4), START + 1_000).unwrap_err();
    assert_eq!(error.to_string(), "Could not save. The disk is full.");
    assert_eq!(selected(&game).value, Digit::EMPTY);
    game.set_focused(false, START + 2_000).unwrap_err();
    game.set_focused(true, START + 5_000).unwrap_err();

    game.store.failing.set(false);
    game.enter(digit(4), START + 6_000).unwrap();
    assert_eq!(selected(&game).value, digit(4));
    assert_eq!(game.elapsed_ms(), 3_000);
}

#[test]
fn the_store_always_matches_the_session() {
    let mut game = game();
    game.set_focused(true, START).unwrap();
    game.enter(digit(1), START + 500).unwrap();
    game.undo(START + 900).unwrap();
    assert_eq!(&saved(&game), game.session.record());
    game.tick(START + 1_500).unwrap();
    game.set_focused(false, START + 2_000).unwrap();
    assert_eq!(saved(&game).active_ms, Some(2_000));
    assert_eq!(game.elapsed_ms(), 2_000);
}

#[test]
fn an_idle_board_saves_time_every_few_seconds() {
    let mut game = game();
    game.set_focused(true, START).unwrap();
    for second in 1..=12 {
        game.tick(START + second * 1_000).unwrap();
        assert_eq!(game.elapsed_ms(), second * 1_000);
    }
    assert_eq!(game.store.time_saves.get(), 2);
    assert_eq!(saved(&game).active_ms, Some(10_000));
}

#[test]
fn a_resumed_game_goes_on_where_it_was() {
    let mut game = game();
    game.set_focused(true, START).unwrap();
    game.enter(digit(1), START + 1_000).unwrap();
    game.select(index(9, 1));
    game.set_focused(false, START + 3_000).unwrap();

    let mut again = Game::resume(puzzle(), saved(&game), Rc::clone(&game.store)).unwrap();
    assert_eq!(again.selected(), index(1, 3));
    assert_eq!(again.mistakes(), 1);
    assert_eq!(again.elapsed_ms(), 3_000);
    again.set_focused(true, START + 60_000).unwrap();
    again.undo(START + 61_000).unwrap();
    assert_eq!(again.elapsed_ms(), 4_000);
    assert_eq!(&saved(&again), again.session.record());
}

#[test]
fn a_move_made_in_another_window_is_never_overwritten() {
    let mut game = game();
    let mut other = Game::resume(puzzle(), saved(&game), Rc::clone(&game.store)).unwrap();
    other.enter(digit(1), START + 1_000).unwrap();
    let refused = game.enter(digit(2), START + 2_000);
    assert!(matches!(refused, Err(StoreError::Changed)));
    assert_eq!(selected(&game).value, Digit::EMPTY);
    assert_eq!(&saved(&game), other.session.record());
}

#[test]
fn a_contradictory_history_is_reported_as_damaged() {
    let mut game = game();
    game.enter(digit(1), START).unwrap();
    let mut attempt = saved(&game);
    attempt.moves[0].value = digit(2);
    let refused = Game::resume(puzzle(), attempt, Rc::clone(&game.store));
    assert!(matches!(refused, Err(StoreError::Damaged(_))));
}

#[test]
fn remaining_counts_what_is_on_the_board() {
    let mut game = game();
    let before = remaining(game.board())[3];
    game.enter(digit(4), START).unwrap();
    assert_eq!(remaining(game.board())[3], before - 1);
}
