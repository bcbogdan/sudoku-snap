use std::{fs, path::Path};

use rune::{ClipboardContent, Key};

use super::window::{Home, PHOTO, SMALLEST, Window};

fn create(home: &Home) -> Window {
    let mut window = home.open();
    window.command('n');
    window.spoken();
    window
}

#[test]
fn reading_a_photo_can_be_cancelled() {
    let home = Home::new();
    let mut window = create(&home);
    window.key(Key::Enter);
    window
        .0
        .resolve_file_dialog(Some(Path::new(PHOTO).into()))
        .unwrap();
    window.0.frame(0.016);
    window.0.frame(0.016);
    assert!(window.shows("cancel-photo"));
    window.key(Key::Enter);
    let message = "Photo processing cancelled. Choose another photo or enter clues manually.";
    assert!(window.says(message), "{:?}", window.texts());
    assert_eq!(window.focused().as_deref(), Some("choose-photo"));
    std::thread::sleep(std::time::Duration::from_millis(500));
    window.settle();
    assert!(window.says(message));
    assert!(home.store().library().unwrap().entries.is_empty());
}

#[test]
fn closing_the_file_dialog_changes_nothing() {
    let home = Home::new();
    let mut window = create(&home);
    window.key(Key::Enter);
    window.answer_file_dialog(None);
    assert_eq!(window.focused().as_deref(), Some("choose-photo"));
    assert!(!window.shows("notice"));
}

#[test]
fn a_file_that_is_not_a_photo_is_explained() {
    let home = Home::new();
    let notes = home.database().with_file_name("notes.txt");
    fs::write(&notes, "hello").unwrap();
    let mut window = create(&home);
    window.0.drop_files(vec![notes], Some((300.0, 300.0)));
    window.settle();
    window.wait_for("notice");
    for _ in 0..200 {
        if window.says("Please choose an image file.") {
            window.audit();
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        window.settle();
    }
    panic!("{:?}", window.texts());
}

#[test]
fn pasting_text_says_there_is_no_image() {
    let home = Home::new();
    let mut window = create(&home);
    window.0.paste_content(ClipboardContent::default());
    window.settle();
    window.0.paste("hello");
    window.settle();
    assert_eq!(
        window.spoken(),
        ["No image on the clipboard. Copy an image, then paste again."]
    );
}

#[test]
fn a_photo_can_be_dropped_on_any_screen() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[]);
    let mut window = home.open();
    window.key(Key::Enter);
    window
        .0
        .drop_files(vec![PHOTO.into()], Some((300.0, 300.0)));
    window.wait_for("confirm");
    assert!(window.shows("photo"));
}

#[test]
fn dragging_a_file_over_the_window_shows_where_it_goes() {
    let home = Home::new();
    let mut window = create(&home);
    window
        .0
        .drag_files(vec![PHOTO.into()], Some((300.0, 300.0)));
    window.settle();
    assert_eq!(window.name("choose-photo"), "Drop to add");
    window.0.drag_files_leave();
    window.settle();
    assert_eq!(window.name("choose-photo"), "Choose a Sudoku photo");
}

#[test]
fn difficulty_is_one_stop_with_arrows_inside() {
    let home = Home::new();
    let mut window = create(&home);
    window.tab_to("Easy");
    window.key(Key::Right);
    window.key(Key::Right);
    assert_eq!(window.focused().as_deref(), Some("Hard"));
    assert!(window.says("Pencil notes needed: look for pairs and triples."));
    window.key(Key::Tab);
    assert_eq!(window.focused().as_deref(), Some("generate"));
}

#[test]
fn everything_fits_the_smallest_window() {
    let home = Home::new();
    let mut window = home.open_sized(SMALLEST);
    window.command('n');
    window.fits(&[
        "back",
        "choose-photo",
        "paste-image",
        "by-hand",
        "Expert",
        "generate",
    ]);
    window.audit();
}
