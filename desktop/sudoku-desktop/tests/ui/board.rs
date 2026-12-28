use std::{
    thread,
    time::{Duration, Instant},
};

use rune::{Key, Mods, a11y::Action};
use rusqlite::Connection;

use super::window::{Home, SMALLEST, Window, has_state, missing_entries};

fn play(home: &Home) -> Window {
    home.add_game("one", "Quiet Meadow", &[]);
    let mut window = home.open();
    window.key(Key::Enter);
    window.spoken();
    window
}

#[test]
fn the_board_is_a_nine_by_nine_grid() {
    let home = Home::new();
    let window = play(&home);
    let board = window.node("board");
    assert_eq!(board["role"].as_str(), Some("grid"));
    assert_eq!(board["name"].as_str(), Some("Sudoku board"));
    assert_eq!(board["rowCount"].as_u64(), Some(9));
    assert_eq!(board["columnCount"].as_u64(), Some(9));
    let rows = board["children"].as_array().unwrap();
    assert_eq!(rows.len(), 9);
    for (row_index, row) in rows.iter().enumerate() {
        assert_eq!(row["role"].as_str(), Some("row"));
        let name = format!("Row {}", row_index + 1);
        assert_eq!(row["name"].as_str(), Some(name.as_str()));
        let cells = row["children"].as_array().unwrap();
        assert_eq!(cells.len(), 9);
        for (column_index, cell) in cells.iter().enumerate() {
            assert_eq!(cell["role"].as_str(), Some("grid-cell"));
            assert_eq!(cell["rowIndex"].as_u64(), Some(row_index as u64 + 1));
            assert_eq!(cell["columnIndex"].as_u64(), Some(column_index as u64 + 1));
            let parts = cell["children"].as_array();
            assert!(parts.is_none_or(|parts| parts.is_empty()));
        }
    }
}

#[test]
fn cells_say_their_place_value_origin_notes_and_mistake() {
    let home = Home::new();
    let mut window = play(&home);
    assert_eq!(window.name("cell-0"), "Row 1, column 1, 5, given");
    assert!(has_state(&window.node("cell-0"), "read-only"));
    assert_eq!(window.name("cell-2"), "Row 1, column 3, empty");
    window.type_text("n");
    window.type_text("4");
    window.type_text("1");
    assert_eq!(
        window.name("cell-2"),
        "Row 1, column 3, empty, pencil notes 1 4"
    );
    window.type_text("n");
    window.type_text("4");
    assert_eq!(window.name("cell-2"), "Row 1, column 3, 4");
    window.type_text("1");
    assert_eq!(
        window.name("cell-2"),
        "Row 1, column 3, 1, incorrect number"
    );
    assert!(has_state(&window.node("cell-2"), "invalid"));
    window.audit();
}

#[test]
fn changes_are_announced() {
    let home = Home::new();
    let mut window = play(&home);
    window.type_text("1");
    assert_eq!(window.spoken(), ["1 entered. Incorrect number."]);
    window.type_text("n");
    assert_eq!(window.spoken(), ["Pencil notes on."]);
    window.command('z');
    assert_eq!(window.spoken(), ["Move undone. Row 1, column 3, empty."]);
}

#[test]
fn modified_keys_leave_the_board_alone() {
    let home = Home::new();
    let mut window = play(&home);
    window.command('4');
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    window.chord(Key::Text("4".into()), alt);
    window.chord(Key::Right, super::window::primary());
    assert_eq!(window.name("cell-2"), "Row 1, column 3, empty");
    assert_eq!(window.focused().as_deref(), Some("cell-2"));
    assert!(window.spoken().is_empty());
}

#[test]
fn the_mouse_plays_and_leaves_the_keyboard_on_the_board() {
    let home = Home::new();
    let mut window = play(&home);
    window.click("cell-10");
    window.click("digit-7");
    assert_eq!(window.name("cell-10"), "Row 2, column 2, 7");
    assert_eq!(window.focused().as_deref(), Some("cell-10"));
    window.click("undo");
    assert_eq!(window.name("cell-10"), "Row 2, column 2, empty");
    window.type_text("2");
    assert_eq!(window.name("mistakes"), "Mistakes 1");
    window.key(Key::Left);
    assert_eq!(window.focused().as_deref(), Some("cell-9"));
}

#[test]
fn assistive_technology_can_select_a_cell() {
    let home = Home::new();
    let mut window = play(&home);
    let focus = |window: &mut Window, key, action| {
        assert!(window.0.accessibility_action(key, action, None));
        window.settle();
    };
    focus(&mut window, "cell-20", Action::Focus);
    assert_eq!(window.focused().as_deref(), Some("cell-20"));
    assert!(has_state(&window.node("cell-20"), "selected"));
    focus(&mut window, "cell-30", Action::Click);
    assert!(has_state(&window.node("cell-30"), "selected"));
}

#[test]
fn tab_visits_the_board_once() {
    let home = Home::new();
    let mut window = play(&home);
    window.key(Key::Tab);
    assert_eq!(window.focused().as_deref(), Some("notes"));
}

#[test]
fn a_move_that_cannot_be_saved_does_not_happen() {
    let home = Home::new();
    let mut window = play(&home);
    let database = Connection::open(home.database()).unwrap();
    database
        .execute_batch(
            "CREATE TRIGGER refuse BEFORE INSERT ON moves
             BEGIN SELECT RAISE(ABORT, 'refused'); END",
        )
        .unwrap();
    window.type_text("4");
    assert_eq!(window.name("cell-2"), "Row 1, column 3, empty");
    assert!(window.shows("problem") && !window.shows("save-state"));
    assert!(window.spoken()[0].starts_with("Could not use your saved puzzles"));
    window.audit();

    database.execute_batch("DROP TRIGGER refuse").unwrap();
    window.type_text("4");
    assert_eq!(window.name("cell-2"), "Row 1, column 3, 4");
    assert!(window.shows("save-state") && !window.shows("problem"));
}

#[test]
fn the_same_attempt_in_two_windows_stays_whole() {
    let home = Home::new();
    let mut first = play(&home);
    let mut second = home.open();
    second.key(Key::Enter);
    second.type_text("4");
    first.type_text("1");
    assert!(first.says("This puzzle changed in another window. Open it again to continue."));
    assert_eq!(first.name("cell-2"), "Row 1, column 3, empty");
    first.command('l');
    first.key(Key::Enter);
    assert_eq!(first.name("cell-2"), "Row 1, column 3, 4");
    first.type_text("4");
    assert_eq!(first.name("cell-2"), "Row 1, column 3, empty");
}

#[test]
fn time_counts_only_while_playing_and_survives_leaving() {
    let home = Home::new();
    let opened = Instant::now();
    let mut window = play(&home);
    let away = Duration::from_millis(1_100);
    let wait = || thread::sleep(away);
    wait();
    window.0.window_focus(false);
    window.settle();
    wait();
    window.0.window_focus(true);
    window.settle();
    window.command('l');
    let saved = home.store().attempt("one-attempt").unwrap().active_ms;
    let saved = saved.unwrap();
    // A busy machine makes the played part longer, never the part away.
    let most = u64::try_from((opened.elapsed() - away).as_millis()).unwrap();
    assert!((1_100..=most).contains(&saved), "{saved}, not {most}");
    window.key(Key::Enter);
    let seconds = saved / 1_000;
    assert_eq!(
        window.name("timer"),
        format!("Elapsed time 00:00:{seconds:02}")
    );
}

#[test]
fn a_solved_puzzle_can_be_played_again() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &missing_entries());
    let mut window = home.open();
    window.key(Key::Enter);
    assert!(window.says("This attempt is locked."));
    assert!(!window.shows("keypad"));
    window.press("new-attempt");
    assert_eq!(window.focused().as_deref(), Some("cell-2"));
    assert_eq!(window.name("cell-2"), "Row 1, column 3, empty");
    assert_eq!(home.store().library().unwrap().entries[0].attempts.len(), 2);
}

#[test]
fn everything_fits_the_smallest_window() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[]);
    let mut window = home.open_sized(SMALLEST);
    window.key(Key::Enter);
    window.fits(&[
        "board", "timer", "notes", "check", "digit-5", "erase", "undo",
    ]);
}
