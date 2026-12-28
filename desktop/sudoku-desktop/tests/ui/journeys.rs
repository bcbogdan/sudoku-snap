//! From the library to a completed game without a mouse, once for every way to make a puzzle.

use rune::{ClipboardContent, ClipboardImage, Key};
use std::path::Path;
use sudoku_core::{board::Board, record::PuzzleStatus, solver::solve};

use super::window::{CLUES, Home, PHOTO, Window, missing_entries};

fn open_create(home: &Home) -> Window {
    let mut window = home.open();
    window.press("new-puzzle");
    assert_eq!(window.focused().as_deref(), Some("choose-photo"));
    window.audit();
    window
}

fn review_and_solve(home: &Home, window: &mut Window) {
    window.wait_for("confirm");
    window.audit();
    let puzzle = home.store().library().unwrap().entries.remove(0).puzzle;
    assert_eq!(puzzle.status, PuzzleStatus::Draft);
    window.press("confirm");
    window.wait_for("timer");
    solve_shown(home, window);
}

fn solve_shown(home: &Home, window: &mut Window) {
    window.audit();
    let clues = home
        .store()
        .library()
        .unwrap()
        .entries
        .remove(0)
        .puzzle
        .clues;
    let solution = solve(&clues).unwrap().solution.unwrap();
    for (cell, (&clue, &digit)) in clues.cells().iter().zip(solution.cells()).enumerate() {
        if clue == 0 {
            window.go_to(cell);
            window.type_text(&digit.to_string());
        }
    }
    assert_eq!(window.focused().as_deref(), Some("new-attempt"));
    assert!(window.says("This attempt is locked."));
    let spoken = window.spoken();
    assert!(spoken.iter().any(|text| text.starts_with("Completed in")));
    window.audit();
    assert_eq!(
        home.store().library().unwrap().entries[0].completed_count(),
        1
    );
}

#[test]
fn from_a_chosen_file() {
    let home = Home::new();
    let mut window = open_create(&home);
    window.key(Key::Enter);
    window.answer_file_dialog(Some(Path::new(PHOTO)));
    review_and_solve(&home, &mut window);
}

#[test]
fn from_a_pasted_image() {
    let home = Home::new();
    let mut window = open_create(&home);
    let jpeg = std::fs::read(PHOTO).unwrap();
    let limits = rune::ImageLimits::new();
    let decoded = rune::decode_rgba_scaled(jpeg, 2_000, limits);
    let (width, height, rgba) = rune::task::block_on(decoded).unwrap();
    let image = ClipboardImage::from_rgba(width, height, &rgba).unwrap();
    window
        .0
        .paste_content(ClipboardContent::default().with_image(image));
    review_and_solve(&home, &mut window);
}

#[test]
fn from_a_dropped_file() {
    let home = Home::new();
    let mut window = open_create(&home);
    window
        .0
        .drop_files(vec![PHOTO.into()], Some((400.0, 400.0)));
    review_and_solve(&home, &mut window);
}

#[test]
fn from_clues_typed_by_hand() {
    let home = Home::new();
    let mut window = open_create(&home);
    window.press("by-hand");
    assert_eq!(window.focused().as_deref(), Some("cell-0"));
    for (cell, clue) in CLUES.bytes().enumerate().filter(|(_, clue)| *clue != b'0') {
        window.go_to(cell);
        window.type_text(&(clue - b'0').to_string());
    }
    window.press("confirm");
    window.wait_for("timer");
    let saved = home.store().library().unwrap().entries.remove(0).puzzle;
    assert_eq!(saved.clues, Board::parse(CLUES).unwrap());
    solve_shown(&home, &mut window);
}

#[test]
fn from_a_generated_puzzle() {
    let home = Home::new();
    let mut window = open_create(&home);
    window.tab_to("Easy");
    window.key(Key::Right);
    window.press("generate");
    window.wait_for("timer");
    assert!(window.name("title").starts_with("Medium · "));
    solve_shown(&home, &mut window);
}

#[test]
fn quitting_and_coming_back_loses_nothing() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[]);
    let entries = missing_entries();
    let mut window = home.open();
    window.key(Key::Enter);
    for &(cell, digit) in &entries[..5] {
        window.go_to(cell);
        window.type_text(&digit.to_string());
    }
    // No goodbye: the process could have been killed here.
    drop(window);

    let mut window = home.open();
    window.key(Key::Enter);
    for (cell, digit) in &entries[..5] {
        let name = window.name(&format!("cell-{cell}"));
        assert!(name.ends_with(&format!(", {digit}")), "{name}");
    }
    for &(cell, digit) in &entries[5..] {
        window.go_to(cell);
        window.type_text(&digit.to_string());
    }
    assert_eq!(window.focused().as_deref(), Some("new-attempt"));
}
