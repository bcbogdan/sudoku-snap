//! What the store keeps, refuses and survives.

mod support;

use std::{fs, path::Path};

use rusqlite::Connection;
use serde_json::Value;
use sudoku_core::{
    puzzle::DraftPuzzle,
    record::{AttemptRecord, PuzzleRecord},
    session::{Command, SavedTiming, Session},
    time::ActiveInterval,
};
use sudoku_store::{Photo, Store, StoreError};
use support::{START, cell, digit, play, puzzle, reopen, start};

const WEB_RECORDS: &str = include_str!("../../../benchmarks/fixtures/persistence.json");

fn web_records<T: serde::de::DeserializeOwned>(kind: &str) -> Vec<T> {
    let mut fixture: Value = serde_json::from_str(WEB_RECORDS).unwrap();
    serde_json::from_value(fixture[kind].take()).unwrap()
}

fn on_disk() -> (tempfile::TempDir, std::path::PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("nested/puzzles.sqlite3");
    (folder, path)
}

fn tamper(path: &Path, sql: &str) {
    let connection = Connection::open(path).unwrap();
    assert!(connection.execute(sql, []).unwrap() > 0, "{sql}");
}

#[test]
fn web_records_come_back_unchanged() {
    let (_folder, path) = on_disk();
    let puzzles: Vec<PuzzleRecord> = web_records("puzzles");
    let attempts: Vec<AttemptRecord> = web_records("attempts");
    assert!(!puzzles.is_empty() && attempts.iter().any(|attempt| !attempt.moves.is_empty()));
    let store = Store::open(&path).unwrap();
    for puzzle in &puzzles {
        store.add_puzzle(puzzle, None).unwrap();
    }
    for attempt in &attempts {
        store.add_attempt(attempt).unwrap();
    }
    drop(store);

    let store = Store::open(&path).unwrap();
    for puzzle in &puzzles {
        assert_eq!(&store.puzzle(&puzzle.id).unwrap(), puzzle);
    }
    for attempt in &attempts {
        assert_eq!(&store.attempt(&attempt.id).unwrap(), attempt);
    }
    assert_eq!(store.library().unwrap().entries.len(), puzzles.len());
}

#[test]
fn photos_come_back_byte_for_byte() {
    let store = Store::in_memory().unwrap();
    let photo = Photo {
        media_type: "image/jpeg".into(),
        quarter_turns: Some(3),
        bytes: (0..=255).cycle().take(100_000).collect(),
    };
    store
        .add_puzzle(puzzle("with").record(), Some(&photo))
        .unwrap();
    store.add_puzzle(puzzle("without").record(), None).unwrap();
    assert_eq!(store.photo("with").unwrap(), Some(photo));
    assert_eq!(store.photo("without").unwrap(), None);
}

#[test]
fn a_played_attempt_reopens_where_it_was() {
    let (_folder, path) = on_disk();
    let store = Store::open(&path).unwrap();
    let mut session = start(&store, "a");
    for step in 0..40 {
        play(
            &store,
            &mut session,
            support::endless_move(step),
            START + step * 10,
        )
        .unwrap();
    }
    drop(store);
    let store = Store::open(&path).unwrap();
    assert_eq!(reopen(&store, "a").record(), session.record());
}

#[test]
fn completion_locks_the_attempt_and_its_time() {
    let store = Store::in_memory().unwrap();
    let solution = puzzle("a-puzzle").solution().clone();
    let mut session = start(&store, "a");
    for index in 0..81 {
        let command = Command::SetEntry {
            cell: cell(index),
            value: solution.get(cell(index)),
            check: true,
        };
        if session.current().board.get(cell(index)) != solution.get(cell(index)) {
            play(&store, &mut session, command, START + index as u64 * 100).unwrap();
        }
    }
    let saved = store.attempt("a").unwrap();
    assert_eq!(&saved, session.record());
    assert!(saved.completed_at.is_some());
    let later = ActiveInterval::new(START + 50_000, START + 60_000).unwrap();
    let time = store.add_time("a", later).unwrap().unwrap();
    assert_eq!(Some(time.active_ms), saved.duration_ms);
    assert_eq!(store.attempt("a").unwrap(), saved);
    let refused = play(&store, &mut session, Command::Undo, START + 70_000);
    assert!(matches!(refused, Err(StoreError::Changed)));
}

#[test]
fn time_is_saved_apart_from_moves_and_never_twice() {
    let store = Store::in_memory().unwrap();
    start(&store, "a");
    let add = |from, to| {
        let interval = ActiveInterval::new(START + from, START + to).unwrap();
        store.add_time("a", interval).unwrap()
    };
    add(0, 1_000);
    add(500, 1_500);
    let time = add(3_000, 4_000);
    let expected = SavedTiming {
        active_ms: 2_500,
        last_active_end: Some(START + 4_000),
    };
    assert_eq!(time, Some(expected));
    let saved = store.attempt("a").unwrap();
    assert_eq!((saved.active_ms, saved.revision), (Some(2_500), 0));
}

#[test]
fn an_attempt_without_recorded_time_continues_from_its_last_move() {
    let (_folder, path) = on_disk();
    let store = Store::open(&path).unwrap();
    let mut session = start(&store, "a");
    play(&store, &mut session, support::endless_move(0), START + 40).unwrap();
    let mut old = session.export_record();
    old.id = "old".into();
    (old.active_ms, old.last_active_end) = (None, None);
    old.moves[0].elapsed_ms = 700;
    store.add_attempt(&old).unwrap();
    assert_eq!(store.attempt("old").unwrap(), old);
    let interval = ActiveInterval::new(START + 1_000, START + 1_300).unwrap();
    let time = store.add_time("old", interval).unwrap().unwrap();
    assert_eq!(time.active_ms, 1_000);
}

#[test]
fn an_outdated_copy_cannot_overwrite_a_newer_one() {
    let (_folder, path) = on_disk();
    let (ours, theirs) = (Store::open(&path).unwrap(), Store::open(&path).unwrap());
    let mut mine = start(&ours, "a");
    let mut other = reopen(&theirs, "a");
    play(&theirs, &mut other, support::endless_move(0), START + 10).unwrap();
    let refused = play(&ours, &mut mine, support::endless_move(1), START + 20);
    assert!(matches!(refused, Err(StoreError::Changed)));
    assert!(mine.record().moves.is_empty());
    assert_eq!(reopen(&ours, "a").record(), other.record());

    let clues = mine.record().initial.board.clone();
    let draft = DraftPuzzle::new("draft".into(), "Draft", clues, START).unwrap();
    ours.add_puzzle(draft.record(), None).unwrap();
    let first = draft.with_clue(cell(2), digit(4), START).unwrap();
    let second = draft.with_clue(cell(3), digit(6), START).unwrap();
    theirs.save_puzzle(first.record(), 0).unwrap();
    let refused = ours.save_puzzle(second.record(), 0);
    assert!(matches!(refused, Err(StoreError::Changed)));
    assert_eq!(&ours.puzzle("draft").unwrap(), first.record());
}

#[test]
fn finishing_a_review_saves_the_puzzle_and_attempt_together() {
    let store = Store::in_memory().unwrap();
    let ready = puzzle("p");
    let clues = ready.clues().clone();
    let draft = DraftPuzzle::new("p".into(), "Draft", clues, START).unwrap();
    store.add_puzzle(draft.record(), None).unwrap();
    let ready = draft.finalize(START).unwrap();
    let session = Session::new("a".into(), &ready, START).unwrap();
    let outdated = store.finish_review(ready.record(), 7, session.record());
    assert!(matches!(outdated, Err(StoreError::Changed)));
    assert!(matches!(store.attempt("a"), Err(StoreError::Missing(_))));
    assert_eq!(&store.puzzle("p").unwrap(), draft.record());

    store
        .finish_review(ready.record(), 0, session.record())
        .unwrap();
    assert_eq!(&store.puzzle("p").unwrap(), ready.record());
    assert_eq!(&store.attempt("a").unwrap(), session.record());
}

#[test]
fn a_failed_write_saves_nothing() {
    let (_folder, path) = on_disk();
    let store = Store::open(&path).unwrap();
    let mut session = start(&store, "a");
    play(&store, &mut session, support::endless_move(0), START + 10).unwrap();
    let before = session.export_record();
    // The move is written before the timer, so this fails halfway through the transaction.
    let saboteur = Connection::open(&path).unwrap();
    saboteur
        .execute_batch(
            "CREATE TRIGGER broken BEFORE INSERT ON timers
             BEGIN SELECT RAISE(ABORT, 'no space'); END",
        )
        .unwrap();
    play(&store, &mut session, support::endless_move(1), START + 20).unwrap_err();
    assert_eq!(session.record(), &before);
    assert_eq!(store.attempt("a").unwrap(), before);

    saboteur.execute_batch("DROP TRIGGER broken").unwrap();
    play(&store, &mut session, support::endless_move(1), START + 20).unwrap();
    assert_eq!(&store.attempt("a").unwrap(), session.record());
}

#[test]
fn a_locked_file_reports_busy_and_then_recovers() {
    let (_folder, path) = on_disk();
    let store = Store::open(&path).unwrap();
    let mut session = start(&store, "a");
    let other = Connection::open(&path).unwrap();
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    let refused = play(&store, &mut session, support::endless_move(0), START + 10);
    assert!(matches!(refused, Err(StoreError::Busy)), "{refused:?}");
    assert_eq!(store.library().unwrap().entries.len(), 1);
    other.execute_batch("COMMIT").unwrap();
    play(&store, &mut session, support::endless_move(0), START + 10).unwrap();
}

#[test]
fn damaged_rows_do_not_hide_healthy_ones() {
    let (_folder, path) = on_disk();
    let store = Store::open(&path).unwrap();
    for id in ["healthy", "cut", "wrong", "clues"] {
        let mut session = start(&store, id);
        for step in 0..5 {
            play(
                &store,
                &mut session,
                support::endless_move(step),
                START + step,
            )
            .unwrap();
        }
    }
    drop(store);
    tamper(
        &path,
        "DELETE FROM moves WHERE attempt_id = 'cut' AND step = 4",
    );
    tamper(
        &path,
        "UPDATE moves SET board = 'x' WHERE attempt_id = 'wrong'",
    );
    tamper(
        &path,
        "UPDATE puzzles SET clues = '12' WHERE id = 'clues-puzzle'",
    );

    let store = Store::open(&path).unwrap();
    let library = store.library().unwrap();
    assert_eq!(library.unreadable, 1);
    assert_eq!(library.entries.len(), 3);
    for entry in &library.entries {
        assert_eq!(entry.damaged(), entry.puzzle.id != "healthy-puzzle");
    }
    reopen(&store, "healthy");
    for id in ["cut", "wrong"] {
        let refused = store.attempt(id);
        assert!(matches!(refused, Err(StoreError::Damaged(_))), "{id}");
    }
    let refused = store.puzzle("clues-puzzle");
    assert!(matches!(refused, Err(StoreError::Damaged(_))));
}

#[test]
fn the_library_shows_the_attempt_to_go_on_with() {
    let store = Store::in_memory().unwrap();
    let mut session = start(&store, "older");
    play(
        &store,
        &mut session,
        Command::EnterDigit {
            cell: cell(2),
            value: digit(4),
            check: true,
        },
        START,
    )
    .unwrap();
    let mut newer = session.export_record();
    newer.id = "newer".into();
    newer.started_at += 5;
    newer.moves.clear();
    newer.revision = 0;
    (newer.completed_at, newer.duration_ms) = (Some(START), Some(1));
    store.add_attempt(&newer).unwrap();

    let library = store.library().unwrap();
    let entry = &library.entries[0];
    assert_eq!(entry.attempts[0].id, "newer");
    assert_eq!(entry.current_attempt().unwrap().id, "older");
    let opened = store.current_attempt(&entry.puzzle.id).unwrap();
    assert_eq!(opened.as_deref(), Some("older"));
    assert_eq!(store.current_attempt("missing").unwrap(), None);
    assert_eq!(entry.completed_count(), 1);
    let preview = entry.preview.as_ref().unwrap();
    assert_eq!(preview.board.get(cell(2)), digit(4));
    assert!(!preview.completed);
}

#[test]
fn a_newer_file_is_refused_untouched() {
    let (folder, path) = on_disk();
    drop(Store::open(&path).unwrap());
    let connection = Connection::open(&path).unwrap();
    connection.pragma_update(None, "user_version", 99).unwrap();
    drop(connection);
    let before = fs::read(&path).unwrap();
    let refused = Store::open(&path);
    assert!(matches!(refused, Err(StoreError::Newer)));
    assert!(refused.unwrap_err().to_string().contains("newer version"));
    assert_eq!(fs::read(&path).unwrap(), before);
    let files = fs::read_dir(folder.path().join("nested")).unwrap().count();
    assert_eq!(files, 1);
}

#[test]
fn other_files_are_refused_untouched() {
    let (_folder, path) = on_disk();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let text = "Notes about my holiday. ".repeat(20);
    fs::write(&path, &text).unwrap();
    assert!(matches!(Store::open(&path), Err(StoreError::Foreign)));
    assert_eq!(fs::read_to_string(&path).unwrap(), text);

    fs::remove_file(&path).unwrap();
    let other = Connection::open(&path).unwrap();
    other.execute_batch("CREATE TABLE recipes (id)").unwrap();
    drop(other);
    let before = fs::read(&path).unwrap();
    assert!(matches!(Store::open(&path), Err(StoreError::Foreign)));
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn settings_are_replaced() {
    let store = Store::in_memory().unwrap();
    assert_eq!(store.setting("theme").unwrap(), None);
    store.save_setting("theme", "dark").unwrap();
    store.save_setting("theme", "light").unwrap();
    assert_eq!(store.setting("theme").unwrap().as_deref(), Some("light"));
}

#[test]
fn removing_a_puzzle_takes_everything_of_it_and_nothing_else() {
    let (_folder, path) = on_disk();
    let store = Store::open(&path).unwrap();
    let mut session = start(&store, "gone");
    start(&store, "kept");
    play(&store, &mut session, support::endless_move(0), START).unwrap();
    let contents = store.puzzle_contents("gone-puzzle").unwrap();
    assert_eq!((contents.attempts, contents.moves), (1, 1));
    assert!(!contents.photo);
    store.remove_puzzle("gone-puzzle", &contents).unwrap();

    let connection = Connection::open(&path).unwrap();
    for (table, left) in [("puzzles", 1), ("attempts", 1), ("timers", 1), ("moves", 0)] {
        let sql = format!("SELECT count(*) FROM {table}");
        let count: u32 = connection.query_row(&sql, [], |row| row.get(0)).unwrap();
        assert_eq!(count, left, "{table}");
    }
    let again = store.remove_puzzle("gone-puzzle", &contents);
    assert!(matches!(again, Err(StoreError::Missing("puzzle"))));
}

#[test]
fn a_puzzle_played_or_renamed_elsewhere_is_not_removed_unseen() {
    let (_folder, path) = on_disk();
    let store = Store::open(&path).unwrap();
    let elsewhere = Store::open(&path).unwrap();
    let mut session = start(&elsewhere, "a");
    let agreed = store.puzzle_contents("a-puzzle").unwrap();
    play(&elsewhere, &mut session, support::endless_move(0), START).unwrap();
    let refused = store.remove_puzzle("a-puzzle", &agreed);
    assert!(matches!(refused, Err(StoreError::Changed)));

    let agreed = store.puzzle_contents("a-puzzle").unwrap();
    let mut renamed = elsewhere.puzzle("a-puzzle").unwrap();
    renamed.revision += 1;
    elsewhere
        .save_puzzle(&renamed, renamed.revision - 1)
        .unwrap();
    let refused = store.remove_puzzle("a-puzzle", &agreed);
    assert!(matches!(refused, Err(StoreError::Changed)));

    let agreed = store.puzzle_contents("a-puzzle").unwrap();
    store.remove_puzzle("a-puzzle", &agreed).unwrap();
    let interval = ActiveInterval::new(START, START + 10).unwrap();
    let time = elsewhere.add_time("a", interval);
    assert!(matches!(time, Err(StoreError::Missing("attempt"))));
    let played = play(&elsewhere, &mut session, support::endless_move(1), START);
    assert!(matches!(played, Err(StoreError::Missing("attempt"))));
    let another = elsewhere.add_attempt(session.record());
    assert!(another.is_err(), "an attempt needs its puzzle");
    assert_eq!(store.library().unwrap().entries.len(), 0);
}

#[test]
fn a_link_opened_twice_is_one_puzzle() {
    let store = Store::in_memory().unwrap();
    let shared = |id: &str, key: &str| PuzzleRecord {
        share_key: Some(key.into()),
        ..puzzle(id).record().clone()
    };
    let import = |id, key, legacy| store.import_shared(&shared(id, key), legacy).unwrap();
    assert_eq!(import("first", "new", "old"), "first");
    assert_eq!(import("second", "new", "old"), "first");
    assert_eq!(import("third", "other", "new"), "first", "an old link");
    assert_eq!(import("fourth", "other", "none"), "fourth");
}

#[test]
fn a_damaged_attempt_is_listed_beside_the_others() {
    let (_folder, path) = on_disk();
    let store = Store::open(&path).unwrap();
    let mut session = start(&store, "a");
    play(&store, &mut session, support::endless_move(0), START).unwrap();
    let mut second = session.record().clone();
    second.id = "b".into();
    second.started_at += 5;
    store.add_attempt(&second).unwrap();
    tamper(&path, "DELETE FROM moves WHERE attempt_id = 'b'");
    let attempts = store.attempts("a-puzzle").unwrap();
    let listed: Vec<_> = attempts
        .iter()
        .map(|attempt| (attempt.id.as_str(), attempt.record.is_some()))
        .collect();
    assert_eq!(listed, [("b", false), ("a", true)]);
}
