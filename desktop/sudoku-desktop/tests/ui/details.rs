use rune::Key;

use super::window::{Home, SMALLEST, has_state, missing_entries};

/// Skews the counter that says how many moves there are, which leaves the moves readable.
const SKEW: &str = "UPDATE attempts SET revision = revision + 5 WHERE id = 'one-attempt'";

#[test]
fn attempts_are_started_continued_and_looked_back_on() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &missing_entries());
    let mut window = home.open();
    window.key(Key::Enter);
    window.press("back");
    assert_eq!(window.name("title"), "Quiet Meadow");
    assert!(window.says("30 original clues"));
    assert!(window.says("1 attempt completed"));
    assert_eq!(window.focused().as_deref(), Some("new-attempt"));
    let solved = window.name("attempt-1");
    assert!(solved.starts_with("Attempt 1, Completed"), "{solved}");
    assert!(
        solved.contains("51 moves, 51 of 51 squares filled"),
        "{solved}"
    );
    window.audit();

    window.key(Key::Enter);
    window.type_text("4");
    window.command('[');
    assert_eq!(window.focused().as_deref(), Some("continue"));
    assert_eq!(window.name("continue"), "Continue attempt 2");
    assert!(window.name("attempt-2").contains("1 move, 1 of 51"));
    assert!(window.says("Attempts: 2"));
    window.audit();
    window.key(Key::Enter);
    assert!(window.name("cell-2").ends_with(", 4"));

    window.command('[');
    window.press("attempt-1");
    assert!(window.says("This attempt is locked."));
    window.command('[');
    window.press("back");
    assert!(window.shows("one"));
}

#[test]
fn an_attempt_that_only_replays_says_so() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[(2, 4), (3, 6)]);
    home.sql(SKEW);
    let mut window = home.open();
    window.key(Key::Enter);
    assert!(window.says("You can replay this attempt, but not continue."));
    assert_eq!(window.focused().as_deref(), Some("history"));
    assert!(!window.shows("keypad") && !window.shows("undo"));
    window.audit();
    window.key(Key::Left);
    assert!(window.says("Move 1 of 2"));
    window.type_text("5");
    window.command('z');
    assert!(window.name("cell-2").contains(", 4"));

    window.command('[');
    assert!(!window.shows("continue"));
    let name = window.name("attempt-1");
    assert!(
        name.ends_with("replay this attempt, but not continue."),
        "{name}"
    );
    window.audit();
    window.press("attempt-1");
    window.press("new-attempt");
    assert!(window.name("cell-2").ends_with("empty"));
    assert!(window.shows("keypad"));
}

#[test]
fn an_attempt_removed_elsewhere_is_explained() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[(2, 4)]);
    let mut window = home.open();
    window.key(Key::Enter);
    window.command('[');
    home.sql("DELETE FROM puzzles");
    window.press("continue");
    assert!(window.says("This puzzle is no longer saved on this computer."));
    assert!(window.shows("create-first"));
    window.audit();
}

#[test]
fn a_puzzle_without_attempts_offers_one() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[]);
    home.sql("DELETE FROM attempts");
    let mut window = home.open();
    window.key(Key::Enter);
    assert!(window.says("No attempts yet."));
    assert!(window.says("0 attempts completed"));
    window.audit();
    window.key(Key::Enter);
    assert!(window.shows("timer"));
}

#[test]
fn everything_fits_the_smallest_window() {
    let home = Home::new();
    home.add_game("one", &"Long name ".repeat(8), &[(2, 4)]);
    let mut window = home.open_sized(SMALLEST);
    window.key(Key::Enter);
    window.fits(&[
        "back",
        "rename",
        "share",
        "preferences",
        "undo",
        "history-toggle",
    ]);
    window.command('[');
    window.fits(&["back", "title", "rename", "continue", "new-attempt"]);
    window.tab_to("remove");
    window.fits(&["share", "remove"]);
    assert!(has_state(&window.node("remove"), "focused"));
}
