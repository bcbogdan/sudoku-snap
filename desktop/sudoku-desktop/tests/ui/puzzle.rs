use rune::Key;
use sudoku_core::board::Board;

use super::window::{CLUES, Home, has_state};

#[test]
fn a_puzzle_is_renamed_by_keyboard() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[]);
    let mut window = home.open();
    window.key(Key::Enter);
    window.press("rename");
    assert_eq!(window.focused().as_deref(), Some("field"));
    window.audit();
    window.type_text("  Sunday   paper ");
    window.key(Key::Enter);
    assert!(!window.shows("dialog"));
    assert_eq!(window.spoken(), ["Renamed to Sunday paper."]);
    assert_eq!(window.name("title"), "Sunday paper");
    assert_eq!(home.store().puzzle("one").unwrap().name, "Sunday paper");
    window.command('[');
    window.press("rename");
    window.key(Key::Escape);
    assert_eq!(window.name("title"), "Sunday paper");
    window.press("rename");
    window.key(Key::Backspace);
    window.key(Key::Enter);
    assert!(window.says("Use a puzzle name between 1 and 80 characters."));
    window.audit();
}

#[test]
fn a_draft_is_renamed_and_goes_on() {
    let home = Home::new();
    home.add_draft("one", "Misty Cove");
    let mut window = home.open();
    window.key(Key::Enter);
    window.press("rename");
    window.type_text("Mine");
    window.press("save-name");
    window.press("confirm");
    assert_eq!(window.name("title"), "Mine");
    assert!(window.shows("timer"));
}

#[test]
fn a_name_changed_elsewhere_is_not_overwritten() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[]);
    let mut first = home.open();
    let mut second = home.open();
    for window in [&mut first, &mut second] {
        window.key(Key::Enter);
        window.press("rename");
    }
    for (window, name) in [(&mut first, "First"), (&mut second, "Second")] {
        window.type_text(name);
        window.key(Key::Enter);
    }
    assert!(second.says("This puzzle changed in another window."));
    assert_eq!(home.store().puzzle("one").unwrap().name, "First");
}

#[test]
fn removing_names_what_is_lost_and_asks_first() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[(2, 4), (3, 6)]);
    home.add_game("two", "Amber Maple", &[]);
    let mut window = home.open();
    window.press("one");
    window.command('[');
    window.press("remove");
    assert_eq!(window.focused().as_deref(), Some("close-dialog"));
    assert!(window.says(
        "“Quiet Meadow”, along with 1 attempt with 2 moves, will be removed from this computer. \
         This cannot be undone."
    ));
    window.audit();
    window.key(Key::Enter);
    assert!(home.store().puzzle("one").is_ok());
    assert_eq!(window.focused().as_deref(), Some("remove"));

    window.key(Key::Enter);
    window.press("confirm-remove");
    assert_eq!(window.spoken(), ["Quiet Meadow removed."]);
    assert!(home.store().puzzle("one").is_err());
    assert!(window.shows("two") && !window.shows("one"));
    window.audit();
}

#[test]
fn a_puzzle_played_elsewhere_is_asked_about_again() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[]);
    let mut player = home.open();
    player.key(Key::Enter);
    let mut window = home.open();
    window.key(Key::Enter);
    window.command('[');
    window.press("remove");
    player.type_text("4");
    window.press("confirm-remove");
    assert!(window.says("Check what will be removed."));
    assert!(window.says("1 attempt with 1 move"));
    assert!(home.store().puzzle("one").is_ok());
    window.audit();
    window.press("confirm-remove");

    player.type_text("5");
    assert!(
        player.says("no longer saved on this computer"),
        "{:?}",
        player.texts()
    );
    assert!(
        player.name("cell-2").ends_with(", 4"),
        "shows what was saved last"
    );
    player.command('[');
    assert!(player.shows("create-first"));
}

#[test]
fn a_link_is_shared_and_opened_once() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[]);
    let mut window = home.open();
    window.key(Key::Enter);
    window.press("share");
    let link = window.copied(true);
    assert!(link.starts_with("https://sudoku.orb1t.dev/?p=1."));
    assert!(link.ends_with("&n=Quiet+Meadow"));
    assert_eq!(window.spoken(), ["Link copied to clipboard."]);
    window.audit();

    let friend = Home::new();
    let mut window = friend.open();
    window.command('n');
    window.press("open-link");
    assert_eq!(window.focused().as_deref(), Some("field"));
    window.audit();
    window.type_text("https://sudoku.orb1t.dev/?p=nonsense");
    window.key(Key::Enter);
    assert!(has_state(&window.node("field"), "invalid") || window.shows("dialog-problem"));
    window.audit();
    window.chord(Key::Command('a'), super::window::primary());
    window.type_text(&link);
    window.key(Key::Enter);
    assert_eq!(window.name("title"), "Quiet Meadow");
    assert!(
        window.shows("confirm"),
        "a shared puzzle is checked before playing"
    );
    let saved = friend.store().library().unwrap().entries.remove(0).puzzle;
    assert_eq!(saved.clues, Board::parse(CLUES).unwrap());
    window.press("confirm");
    window.type_text("4");
    window.command('l');

    window.paste(&link);
    assert_eq!(friend.store().library().unwrap().entries.len(), 1);
    assert!(window.shows("continue"), "the puzzle it already made");
}

#[test]
fn a_pasted_link_that_is_broken_is_explained() {
    let home = Home::new();
    let mut window = home.open();
    window.paste("https://sudoku.orb1t.dev/?p=nonsense");
    assert!(window.shows("dialog-problem"));
    window.audit();
    window.key(Key::Escape);
    window.paste("just some words");
    assert!(!window.shows("dialog"));
}

#[test]
fn a_clipboard_that_refuses_shows_the_link() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[]);
    let mut window = home.open();
    window.key(Key::Enter);
    window.press("share");
    window.copied(false);
    assert_eq!(window.focused().as_deref(), Some("field"));
    window.audit();
    window.press("close-dialog");
    assert!(!window.shows("dialog"));
}
