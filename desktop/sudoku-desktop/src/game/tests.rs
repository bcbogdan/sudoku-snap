use super::*;
use crate::puzzle;
use sudoku_core::{
    record::{AttemptRecord, MoveRecord},
    session::AttemptHeader,
};

const START: u64 = 1_000_000;

#[derive(Debug, Default)]
struct FlakyStore {
    inner: MemoryStore,
    failing: bool,
}

impl AttemptStore for FlakyStore {
    fn create(&mut self, attempt: &AttemptRecord) -> Result<(), StoreError> {
        self.inner.create(attempt)
    }

    fn save(
        &mut self,
        header: &AttemptHeader,
        appended: Option<&MoveRecord>,
    ) -> Result<(), StoreError> {
        if self.failing {
            return Err(StoreError("disk full.".into()));
        }
        self.inner.save(header, appended)
    }
}

fn game() -> Game<FlakyStore> {
    let puzzle = puzzle::built_in(START).unwrap();
    Game::start(puzzle, "attempt".into(), FlakyStore::default(), START).unwrap()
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
    assert!(selected(&game).mistake);
    assert_eq!(game.mistakes(), 1);

    assert_eq!(game.toggle_check(), Event::Check(false));
    assert!(!selected(&game).mistake);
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
        "Row 1, column 3, empty, notes 1 4"
    );
    let removed = game.enter(digit(1), START).unwrap();
    assert_eq!(removed.to_string(), "Note 1 removed.");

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
        "Move undone. Row 1, column 3, 1, entered, incorrect."
    );
    assert_eq!(game.selected(), index(1, 3));
    game.undo(START).unwrap();
    assert_eq!(game.undo(START).unwrap(), Event::NothingToUndo);
}

#[test]
fn selection_stops_at_the_edges() {
    let mut game = game();
    game.select(index(1, 9));
    assert_eq!(game.move_selection(Direction::Right), index(1, 9));
    assert_eq!(game.move_selection(Direction::Up), index(1, 9));
    assert_eq!(game.move_selection(Direction::Down), index(2, 9));
    assert_eq!(game.move_selection(Direction::Left), index(2, 8));
}

#[test]
fn completion_locks_the_game_until_it_restarts() {
    let mut game = game();
    game.set_focused(true, START).unwrap();
    let event = solve(&mut game);
    assert_eq!(
        event.to_string(),
        "Puzzle solved in 00:00:05 with 0 mistakes."
    );
    assert!(game.completed());
    assert!(!game.timer_running());
    assert_eq!(game.enter(digit(1), START).unwrap(), Event::Locked);
    assert_eq!(game.undo(START).unwrap(), Event::Locked);
    game.tick(START + 60_000).unwrap();
    assert_eq!(game.elapsed_ms(), 5_000);

    game.restart("second".into(), START + 70_000).unwrap();
    assert!(!game.completed());
    assert!(game.timer_running());
    assert_eq!(game.elapsed_ms(), 0);
    assert_eq!(game.store().inner.attempt().unwrap().id, "second");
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
    game.store.failing = true;
    let error = game.enter(digit(4), START + 1_000).unwrap_err();
    assert_eq!(error.to_string(), "Could not save: disk full.");
    assert_eq!(selected(&game).value, Digit::EMPTY);
    game.set_focused(false, START + 2_000).unwrap_err();
    game.set_focused(true, START + 5_000).unwrap_err();

    game.store.failing = false;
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
    game.tick(START + 1_500).unwrap();
    assert_eq!(game.store().inner.attempt(), Some(game.session.record()));
}

#[test]
fn remaining_counts_what_is_on_the_board() {
    let mut game = game();
    let before = game.remaining()[3];
    game.enter(digit(4), START).unwrap();
    assert_eq!(game.remaining()[3], before - 1);
}
