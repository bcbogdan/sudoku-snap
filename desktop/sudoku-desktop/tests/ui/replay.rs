use rune::Key;

use super::window::{Home, SMALLEST, Window, has_state, missing_entries};

fn open(home: &Home) -> Window {
    home.add_game("one", "Quiet Meadow", &[(2, 4), (3, 1), (3, 6)]);
    let mut window = home.open();
    window.key(Key::Enter);
    window.command('y');
    window
}

#[test]
fn moves_are_stepped_through_by_keyboard() {
    let home = Home::new();
    let mut window = open(&home);
    assert_eq!(window.focused().as_deref(), Some("history"));
    assert!(window.says("Move 3 of 3"));
    assert!(window.says("Number 6 entered · Row 1, column 4 · "));
    assert!(window.name("cell-3").contains("current replay move"));
    window.audit();

    window.key(Key::Left);
    assert_eq!(
        window.spoken(),
        ["Move 2 of 3. Number 1 entered. Row 1, column 4."]
    );
    assert!(window.name("cell-3").contains(", 1, incorrect number"));
    window.key(Key::Home);
    assert!(window.says("Original puzzle · "));
    assert!(window.name("cell-2").ends_with("empty"));
    assert!(has_state(&window.node("first-move"), "disabled"));
    window.audit();
    window.key(Key::End);
    assert!(window.says("Move 3 of 3"));

    window.press("history-toggle");
    assert_eq!(window.focused().as_deref(), Some("cell-3"));
    window.type_text("6");
    assert!(
        window.name("cell-3").ends_with("empty"),
        "the same digit clears it"
    );
}

#[test]
fn the_buttons_step_and_give_up_the_keyboard_at_the_ends() {
    let home = Home::new();
    let mut window = open(&home);
    window.press("previous-move");
    assert_eq!(window.focused().as_deref(), Some("previous-move"));
    window.key(Key::Enter);
    window.key(Key::Enter);
    assert!(window.says("Move 0 of 3"));
    assert_eq!(window.focused().as_deref(), Some("history"));
    window.press("next-move");
    window.key(Key::Right);
    assert!(window.says("Move 2 of 3"));
    window.press("latest-move");
    assert!(window.says("Move 3 of 3"));
    window.click("first-move");
    assert!(window.says("Move 0 of 3"));
    assert_eq!(window.focused().as_deref(), Some("history"));
}

#[test]
fn a_replay_changes_nothing() {
    let home = Home::new();
    let mut window = open(&home);
    window.press("first-move");
    window.tab_to("cell-3");
    window.key(Key::Left);
    assert_eq!(window.focused().as_deref(), Some("cell-2"));
    for text in ["5", "n", "0"] {
        window.type_text(text);
    }
    window.key(Key::Delete);
    window.command('z');
    let attempt = home.store().attempt("one-attempt").unwrap();
    assert_eq!(attempt.moves.len(), 3);
    assert!(window.says("Move 0 of 3"));
    window.command('y');
    assert!(!has_state(&window.node("notes"), "checked"));
}

#[test]
fn the_slider_can_be_dragged() {
    let home = Home::new();
    let mut window = open(&home);
    let [x, y, width, height] = window.rect("history");
    window.0.pointer_down(x + width - 2.0, y + height / 2.0);
    window.0.pointer_move(x + width / 3.0, y + height / 2.0);
    window.settle();
    assert!(window.says("Move 1 of 3"));
    window.0.pointer_move(x, y + height / 2.0);
    window.0.pointer_up(x, y + height / 2.0);
    window.settle();
    assert!(window.says("Move 0 of 3"));
    assert!(window.focused().is_some());
}

#[test]
fn a_completed_attempt_can_be_replayed() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &missing_entries());
    let mut window = home.open();
    window.key(Key::Enter);
    window.press("history-toggle");
    window.key(Key::PageDown);
    assert!(window.says("Move 41 of 51"));
    window.audit();
    window.press("history-toggle");
    assert!(window.says("This attempt is locked."));
}

#[test]
fn an_attempt_without_moves_has_nothing_to_step_through() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[]);
    let mut window = home.open();
    window.key(Key::Enter);
    window.press("history-toggle");
    assert!(window.says("Move 0 of 0"));
    assert_eq!(window.focused().as_deref(), Some("history-toggle"));
    window.audit();
}

#[test]
fn everything_fits_the_smallest_window() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[(2, 4)]);
    let mut window = home.open_sized(SMALLEST);
    window.key(Key::Enter);
    window.command('y');
    window.fits(&[
        "history",
        "first-move",
        "latest-move",
        "move-description",
        "history-toggle",
    ]);
}
