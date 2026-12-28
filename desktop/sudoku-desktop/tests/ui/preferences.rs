use rune::Key;

use super::window::{Home, has_state};

#[test]
fn preferences_are_kept() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[]);
    let mut window = home.open();
    window.command(',');
    assert!(window.shows("dialog"));
    window.audit();
    window.tab_to("System");
    window.key(Key::Right);
    window.key(Key::Right);
    assert_eq!(window.focused().as_deref(), Some("Dark"));
    window.press("default-check");
    window.press("close-dialog");
    assert!(!window.shows("dialog"));
    drop(window);

    let mut window = home.open();
    window.command(',');
    assert!(has_state(&window.node("Dark"), "checked"));
    window.key(Key::Escape);
    assert!(!window.shows("dialog"));
    window.press("one");
    window.type_text("1");
    assert_eq!(window.name("cell-2"), "Row 1, column 3, 1");
}

#[test]
fn a_dialog_keeps_the_keyboard_to_itself() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[]);
    let mut window = home.open();
    window.key(Key::Enter);
    window.command(',');
    window.type_text("4");
    window.command('n');
    window.key(Key::Escape);
    assert_eq!(window.name("cell-2"), "Row 1, column 3, empty");
    assert_eq!(window.focused().as_deref(), Some("cell-2"));
}

#[test]
fn closing_preferences_returns_to_where_the_keyboard_was() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[]);
    let mut window = home.open();
    window.press("preferences");
    window.key(Key::Escape);
    assert_eq!(window.focused().as_deref(), Some("preferences"));
}

#[test]
fn about_names_the_version_and_the_folder() {
    let home = Home::new();
    let mut window = home.open();
    window.command(',');
    window.press("about");
    assert!(window.says(env!("CARGO_PKG_VERSION")));
    assert!(window.says(&home.database().parent().unwrap().display().to_string()));
    window.audit();
    window.key(Key::Enter);
    assert!(!window.shows("dialog"));
}
