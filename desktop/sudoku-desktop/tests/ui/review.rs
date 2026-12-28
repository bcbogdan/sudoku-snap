use rune::Key;
use sudoku_core::record::PuzzleStatus;

use super::window::{Home, PHOTO, SMALLEST, Window, has_state};

fn review(home: &Home) -> Window {
    home.add_draft("draft", "Misty Cove");
    let mut window = home.open();
    window.key(Key::Enter);
    window.spoken();
    window
}

#[test]
fn clues_are_edited_and_saved_at_once() {
    let home = Home::new();
    let mut window = review(&home);
    assert!(window.says("30 clues · Check the numbers before playing."));
    window.go_to(2);
    window.type_text("4");
    assert_eq!(window.name("cell-2"), "Row 1, column 3, 4");
    assert_eq!(window.spoken(), ["4 entered."]);
    assert_eq!(home.store().puzzle("draft").unwrap().clues.clue_count(), 31);
    window.key(Key::Backspace);
    assert_eq!(window.spoken(), ["Clue cleared."]);
    window.audit();
}

#[test]
fn a_conflict_is_marked_and_stops_play() {
    let home = Home::new();
    let mut window = review(&home);
    window.go_to(8);
    window.type_text("5");
    assert_eq!(
        window.spoken(),
        ["5 entered. It is already in this row, column or box."]
    );
    assert!(has_state(&window.node("cell-0"), "invalid"));
    window.press("confirm");
    let message = "These clues conflict or cannot form a solved Sudoku. Check the clues.";
    assert!(window.says(message));
    assert_eq!(window.focused().as_deref(), Some("cell-0"));
    let saved = home.store().puzzle("draft").unwrap();
    assert_eq!(saved.status, PuzzleStatus::Draft);
}

#[test]
fn a_puzzle_with_many_solutions_is_explained() {
    let home = Home::new();
    let mut window = review(&home);
    for cell in [0, 1, 4, 9, 12, 13] {
        window.go_to(cell);
        window.key(Key::Delete);
    }
    window.press("confirm");
    assert!(window.says("This puzzle has more than one solution. Check for missing clues."));
    window.audit();
}

#[test]
fn the_photo_is_shown_again_when_a_draft_is_reopened() {
    let home = Home::new();
    let mut window = home.open();
    window.command('n');
    window
        .0
        .drop_files(vec![PHOTO.into()], Some((300.0, 300.0)));
    window.wait_for("confirm");
    drop(window);
    let mut window = home.open();
    window.key(Key::Enter);
    for _ in 0..500 {
        if window.says("Original Sudoku photo") {
            window.press("zoom-in");
            assert!(window.says("Photo zoom · 1.5×"));
            window.tab_to("photo");
            window.audit();
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        window.settle();
    }
    panic!("{:?}", window.texts());
}

#[test]
fn everything_fits_the_smallest_window() {
    let home = Home::new();
    let mut window = home.open_sized(SMALLEST);
    window.command('n');
    window
        .0
        .drop_files(vec![PHOTO.into()], Some((300.0, 300.0)));
    window.wait_for("confirm");
    window.press("confirm");
    let keys = ["board", "photo", "zoom-in", "erase", "confirm"];
    if window.shows("confirm") {
        window.fits(&keys);
    }
    window.command('n');
    window.press("by-hand");
    window.press("confirm");
    assert!(window.says("Add at least 17 clues before starting."));
    window.fits(&["board", "problem", "erase", "confirm"]);
}

#[test]
fn a_restored_photo_is_turned_once_and_remembered() {
    let home = Home::new();
    home.add_draft("one", "Misty Cove");
    let photo = std::fs::read(super::window::PHOTO).unwrap();
    let database = rusqlite::Connection::open(home.database()).unwrap();
    let sql = "INSERT INTO photos (puzzle_id, media_type, bytes) VALUES ('one', 'image/jpeg', ?)";
    database.execute(sql, [photo]).unwrap();
    let mut window = home.open();
    window.press("one");
    let saved = || home.store().photo("one").unwrap().unwrap().quarter_turns;
    for _ in 0..3_000 {
        window.settle();
        if saved().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(saved(), Some(0));
    assert!(window.says("Original Sudoku photo"));
}

#[test]
fn the_hint_speaks_of_highlights_only_if_there_are_some() {
    let home = Home::new();
    home.add_draft("one", "Misty Cove");
    let mut window = home.open();
    window.press("one");
    assert!(!window.says("Highlighted clues"));
    assert!(window.says("Select a square"));
    window.command('l');
    home.sql("UPDATE puzzles SET uncertain = '[4]'");
    window.press("one");
    assert!(window.says("Highlighted clues need review."));
}
