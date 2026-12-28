use std::{fs, path::Path};

use rune::Key;

use super::window::{Home, SMALLEST, Window, missing_entries};

fn back_up(window: &mut Window, path: &Path) {
    window.press("backup");
    window.press("create-backup");
    let suggested = window.0.file_dialog().unwrap();
    let suggested = format!("{suggested:?}");
    assert!(suggested.contains(".sudokubackup"), "{suggested}");
    window.answer_file_dialog(Some(path));
    window.wait_for("close-backup");
}

fn open_backup(window: &mut Window, path: &Path) {
    window.press("backup");
    window.press("open-backup");
    window.answer_file_dialog(Some(path));
    window.wait_for("close-backup");
}

fn records(home: &Home) -> String {
    let store = home.store();
    let library = store.library().unwrap();
    let puzzles = library.entries.into_iter().map(|entry| {
        let attempts = store.attempts(&entry.puzzle.id).unwrap();
        let photo = store.photo(&entry.puzzle.id).unwrap();
        format!("{:?} {attempts:?} {photo:?}\n", entry.puzzle)
    });
    puzzles.collect()
}

#[test]
fn a_library_moves_to_another_computer_by_keyboard() {
    let old = Home::new();
    old.add_game("solved", "Amber Maple", &missing_entries());
    old.add_game("playing", "Quiet Meadow", &[(2, 4), (3, 6)]);
    old.add_draft("draft", "Misty Cove");
    let file = old.database().with_file_name("mine.sudokubackup");
    let mut window = old.open();
    back_up(&mut window, &file);
    assert_eq!(window.spoken().pop().unwrap(), "Your backup is saved.");
    assert_eq!(window.focused().as_deref(), Some("close-backup"));
    assert!(window.says("3 puzzles, 2 attempts ("));
    assert!(window.says(&file.display().to_string()));
    window.audit();
    window.key(Key::Enter);
    assert_eq!(window.focused().as_deref(), Some("create-backup"));

    let new = Home::new();
    let mut window = new.open();
    assert_eq!(window.name("backup"), "Restore a backup");
    open_backup(&mut window, &file);
    assert_eq!(window.focused().as_deref(), Some("restore"));
    assert!(window.says("Restore this backup?"));
    assert!(window.says("3 puzzles and 2 attempts will be added."));
    window.audit();
    window.key(Key::Enter);
    window.wait_for("close-backup");
    assert_eq!(window.spoken().pop().unwrap(), "Your backup is restored.");
    assert!(window.says("3 puzzles and 2 attempts were added."));
    window.audit();
    assert_eq!(records(&new), records(&old));
    window.press("back");
    assert!(window.shows("solved") && window.shows("playing") && window.shows("draft"));

    open_backup(&mut window, &file);
    assert!(window.says("Nothing to restore"));
    assert!(!window.shows("restore"));
    window.audit();
}

#[test]
fn a_library_that_changed_shows_the_new_plan_first() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[(2, 4)]);
    let file = home.database().with_file_name("mine.sudokubackup");
    let mut window = home.open();
    back_up(&mut window, &file);
    window.press("back");
    home.sql("DELETE FROM puzzles WHERE id = 'one'");
    open_backup(&mut window, &file);
    home.add_game("one", "Quiet Meadow", &[(2, 4)]);
    home.add_draft("two", "Misty Cove");
    window.press("restore");
    window.wait_for("changed");
    assert!(window.name("changed").is_empty() || window.says("so nothing was restored"));
    assert!(window.says("Nothing to restore"));
    window.audit();
}

#[test]
fn a_file_that_is_no_backup_is_refused() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[]);
    let before = records(&home);
    let file = home.database().with_file_name("photo.jpeg");
    fs::write(&file, "not a backup").unwrap();
    let mut window = home.open();
    open_backup(&mut window, &file);
    assert!(window.says("Nothing was restored. "));
    window.audit();
    window.key(Key::Enter);
    assert!(!window.shows("problem"));

    let nowhere = home.database().with_file_name("missing").join("b");
    window.press("create-backup");
    window.answer_file_dialog(Some(&nowhere));
    window.wait_for("close-backup");
    assert!(window.says("No backup was made. "));
    assert_eq!(records(&home), before);
}

#[test]
fn closing_the_file_dialog_changes_nothing() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[]);
    let mut window = home.open();
    window.press("backup");
    window.press("create-backup");
    window.answer_file_dialog(None);
    window.press("open-backup");
    window.answer_file_dialog(None);
    assert!(!window.shows("outcome"));
    assert_eq!(window.focused().as_deref(), Some("open-backup"));
}

#[test]
fn a_dropped_backup_opens() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[]);
    let file = home.database().with_file_name("renamed.bin");
    let mut window = home.open();
    back_up(&mut window, &file);
    window.press("back");
    window.0.drop_files(vec![file], Some((400.0, 400.0)));
    window.wait_for("close-backup");
    assert!(window.says("Nothing to restore"));
}

#[test]
fn cancelling_leaves_no_file_and_no_puzzles() {
    let home = Home::new();
    for number in 0..12 {
        home.add_draft(&number.to_string(), "Quiet Meadow");
    }
    home.sql(
        "INSERT INTO photos (puzzle_id, media_type, bytes) SELECT id, 'image/jpeg', \
         CAST(x'FFD8FFE0' || randomblob(15000000) AS BLOB) FROM puzzles",
    );
    let file = home.database().with_file_name("mine.sudokubackup");
    let mut window = home.open();
    window.press("backup");
    window.press("create-backup");
    window.answer_file_dialog(Some(&file));
    assert_eq!(
        window.focused().as_deref(),
        Some("cancel-backup"),
        "{:?}",
        window.texts()
    );
    window.key(Key::Enter);
    window.wait_for("cancelled");
    assert!(
        window.says("Cancelled. No backup was made."),
        "{:?}",
        window.texts()
    );
    assert!(!file.exists());
    let left = fs::read_dir(file.parent().unwrap()).unwrap();
    let left: Vec<_> = left.map(|entry| entry.unwrap().file_name()).collect();
    assert!(
        left.iter()
            .all(|name| !name.to_string_lossy().contains(".part")),
        "{left:?}"
    );
    assert_eq!(window.focused().as_deref(), Some("create-backup"));
}

#[test]
fn everything_fits_the_smallest_window() {
    let home = Home::new();
    home.add_game("one", "Quiet Meadow", &[]);
    let file = home.database().with_file_name("mine.sudokubackup");
    let mut window = home.open_sized(SMALLEST);
    back_up(&mut window, &file);
    window.fits(&["create-backup", "open-backup", "close-backup"]);
}
