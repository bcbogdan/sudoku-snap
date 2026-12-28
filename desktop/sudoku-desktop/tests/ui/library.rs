use rune::Key;
use rusqlite::Connection;

use super::window::{Home, SMALLEST, has_state, missing_entries};

#[test]
fn an_empty_library_offers_a_first_puzzle() {
    let home = Home::new();
    let mut window = home.open();
    assert!(window.says("A place for every puzzle."));
    window.audit();
    window.press("create-first");
    assert!(window.says("A new puzzle."));
}

#[test]
fn cards_say_what_they_hold() {
    let home = Home::new();
    home.add_game("solved", "Amber Maple", &missing_entries());
    home.add_game("playing", "Quiet Meadow", &[(2, 4), (3, 6)]);
    home.add_draft("draft", "Misty Cove");
    let mut window = home.open();
    assert!(window.says("3 puzzles · 1 puzzle completed"));
    assert_eq!(
        window.name("playing"),
        "Quiet Meadow, 2 of 51 filled, 30 clues, 1 attempt"
    );
    assert_eq!(
        window.name("solved"),
        "Amber Maple, 1 completed, 30 clues, 1 attempt"
    );
    assert_eq!(
        window.name("draft"),
        "Misty Cove, Draft, 30 clues, 0 attempts"
    );
    window.audit();
}

#[test]
fn filters_show_what_they_say() {
    let home = Home::new();
    home.add_game("solved", "Amber Maple", &missing_entries());
    home.add_game("playing", "Quiet Meadow", &[]);
    let mut window = home.open();
    window.press("In progress");
    assert!(window.shows("playing") && !window.shows("solved"));
    assert_eq!(window.spoken(), ["1 puzzle shown."]);
    assert_eq!(window.name("In progress"), "In progress, 1 puzzle");
    window.press("Completed");
    assert!(window.shows("solved") && !window.shows("playing"));
    window.audit();
}

#[test]
fn a_filter_with_no_matches_says_so() {
    let home = Home::new();
    home.add_draft("draft", "Misty Cove");
    let mut window = home.open();
    window.press("Completed");
    assert!(window.says("No completed puzzles yet."));
    window.press("In progress");
    assert!(window.says("No puzzles in progress yet."));
}

#[test]
fn a_long_library_can_be_walked_by_keyboard() {
    let home = Home::new();
    for number in 0..60 {
        home.add_game(&format!("p{number:02}"), &format!("Puzzle {number}"), &[]);
    }
    let mut window = home.open();
    assert_eq!(window.focused().as_deref(), Some("p00"));
    window.audit();
    for number in 1..60 {
        window.key(Key::Tab);
        assert_eq!(window.focused(), Some(format!("p{number:02}")));
        let [_, y, _, height] = window.rect(&format!("p{number:02}"));
        assert!(y >= 0.0 && y + height <= 760.0, "p{number:02} at {y}");
    }
    window.key(Key::Enter);
    assert_eq!(window.name("title"), "Puzzle 59");
}

#[test]
fn a_damaged_attempt_can_be_replaced() {
    let home = Home::new();
    home.add_game("bad", "Brisk Fern", &[(2, 4), (3, 6)]);
    home.add_game("good", "Quiet Meadow", &[]);
    home.sql("DELETE FROM moves WHERE attempt_id = 'bad-attempt'");

    let mut window = home.open();
    assert!(window.shows("good"));
    assert!(window.name("bad").ends_with("latest attempt can’t be read"));
    window.press("bad");
    let problem = "This attempt’s saved moves are damaged, so it cannot be opened.";
    assert_eq!(window.spoken(), [problem]);
    assert_eq!(window.focused().as_deref(), Some("new-attempt"));
    assert!(
        window
            .name("attempt-1")
            .ends_with("damaged, so this attempt can’t be opened.")
    );
    window.audit();
    window.key(Key::Enter);
    window.type_text("4");
    window.command('l');
    window.press("bad");
    assert_eq!(window.name("title"), "Brisk Fern");
    assert!(window.name("cell-2").ends_with(", 4"));
}

#[test]
fn a_damaged_puzzle_does_not_hide_the_others() {
    let home = Home::new();
    home.add_game("bad", "Brisk Fern", &[]);
    home.add_game("good", "Quiet Meadow", &[]);
    let database = Connection::open(home.database()).unwrap();
    database
        .execute("UPDATE puzzles SET clues = 'x' WHERE id = 'bad'", [])
        .unwrap();
    let window = home.open();
    assert!(window.shows("good") && !window.shows("bad"));
    assert!(window.says("1 damaged puzzle is not shown."));
}

#[test]
fn a_newer_file_is_refused_with_a_way_to_retry() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[]);
    let version = |value: i64| {
        let database = Connection::open(home.database()).unwrap();
        let old: i64 = database
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        database.pragma_update(None, "user_version", value).unwrap();
        old
    };
    let current = version(999);
    let mut window = home.open();
    assert!(window.says("newer version of this app"));
    window.command('n');
    assert!(window.shows("retry"));
    window.audit();
    version(current);
    window.press("retry");
    assert!(window.shows("one"));
}

#[test]
fn everything_fits_the_smallest_window() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[]);
    let window = home.open_sized(SMALLEST);
    window.fits(&[
        "new-puzzle",
        "preferences",
        "Completed",
        "one",
        "storage-note",
    ]);
    assert!(has_state(&window.node("one"), "focused"));
}
