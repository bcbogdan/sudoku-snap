//! Backing up and restoring: what comes back, what is refused, and what survives damage,
//! changes made meanwhile, cancelling and being killed.

mod support;

use std::{
    collections::BTreeMap,
    env, fs,
    io::{Read, Write},
    ops::ControlFlow,
    path::{Path, PathBuf},
    process::{self, Stdio},
    thread,
    time::{Duration, Instant},
};

use rusqlite::{Connection, types::Value as Column};
use serde_json::Value;
use sudoku_core::{
    backup::BackupError,
    puzzle::DraftPuzzle,
    record::{AttemptRecord, PuzzleRecord},
    session::{Command, CommandContext, Session},
};
use sudoku_store::{
    Photo, Store, StoreError,
    backup::{BackupFailure, BackupReport, OpenedBackup, Outcome, Progress, RestorePreview, Step},
};
use support::{START, cell, digit, endless_move, play, puzzle, start};

const MADE: u64 = 1_700_000_000_000;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../benchmarks/fixtures/backup")
        .join(name)
}

fn json(name: &str) -> Value {
    serde_json::from_slice(&fs::read(fixture(name)).unwrap()).unwrap()
}

fn go_on(_: Progress) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

fn open(path: &Path) -> OpenedBackup {
    OpenedBackup::open(path, &mut go_on).unwrap()
}

fn restore(store: &Store, path: &Path) -> RestorePreview {
    let backup = open(path);
    let agreed = store.preview_restore(&backup, &mut go_on).unwrap();
    let outcome = store.restore(&backup, &agreed, &mut go_on).unwrap();
    assert_eq!(outcome, Outcome::Restored(agreed));
    agreed
}

fn back_up(store: &Store, path: &Path) -> BackupReport {
    let made = store.back_up(path, MADE, &mut go_on).unwrap();
    assert_eq!(made.size, fs::metadata(path).unwrap().len());
    made.report
}

fn fill(store: &Store, records: &Value) {
    let records = |kind: &str| records[kind].as_object().unwrap().values().cloned();
    for puzzle in records("puzzles") {
        let puzzle: PuzzleRecord = serde_json::from_value(puzzle).unwrap();
        store.add_puzzle(&puzzle, None).unwrap();
    }
    for attempt in records("attempts") {
        let attempt: AttemptRecord = serde_json::from_value(attempt).unwrap();
        store.add_attempt(&attempt).unwrap();
    }
}

/// The records in the shape of the fixtures, without photos.
fn records(store: &Store) -> Value {
    let mut puzzles = BTreeMap::new();
    let mut attempts = BTreeMap::new();
    let library = store.library().unwrap();
    assert_eq!(library.unreadable, 0);
    for entry in library.entries {
        for summary in &entry.attempts {
            let attempt = store.attempt(&summary.id).unwrap();
            attempts.insert(summary.id.clone(), attempt);
        }
        puzzles.insert(entry.puzzle.id.clone(), entry.puzzle);
    }
    serde_json::json!({ "puzzles": puzzles, "attempts": attempts })
}

/// Every row of every table a restore may touch.
fn everything(path: &Path) -> Vec<Vec<Column>> {
    let connection = Connection::open(path).unwrap();
    let mut rows = Vec::new();
    for table in ["puzzles", "photos", "attempts", "moves", "timers"] {
        let sql = format!("SELECT * FROM {table} ORDER BY 1, 2");
        let mut statement = connection.prepare(&sql).unwrap();
        let columns = statement.column_count();
        let found = statement.query_map([], |row| (0..columns).map(|at| row.get(at)).collect());
        rows.extend(found.unwrap().map(Result::unwrap));
    }
    rows
}

fn tamper(path: &Path, sql: &str) {
    let connection = Connection::open(path).unwrap();
    connection
        .pragma_update(None, "foreign_keys", false)
        .unwrap();
    assert!(connection.execute(sql, []).unwrap() > 0, "{sql}");
}

#[test]
fn the_shared_fixture_goes_through_unchanged() {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::in_memory().unwrap();
    let preview = restore(&store, &fixture("everyday.sudokubackup"));
    assert_eq!((preview.damaged, preview.unreadable), (1, 1));

    let mut expected = json("everyday.json");
    let photos = expected.as_object_mut().unwrap().remove("photos").unwrap();
    assert_eq!(records(&store), expected);
    for (id, photo) in photos.as_object().unwrap() {
        let saved = store.photo(id).unwrap().unwrap();
        let (media_type, bytes): (String, Vec<u8>) = serde_json::from_value(photo.clone()).unwrap();
        assert_eq!(saved.media_type, media_type);
        assert_eq!(saved.bytes, bytes);
        assert_eq!(saved.quarter_turns, None, "the format does not say");
    }

    let copy = folder.path().join("copy.sudokubackup");
    let report = back_up(&store, &copy);
    assert_eq!(report.damaged, 1);
    let second = Store::in_memory().unwrap();
    restore(&second, &copy);
    assert_eq!(records(&second), expected);

    let again = restore(&store, &fixture("everyday.sudokubackup"));
    assert!(again.summary.changes_nothing(), "{again:?}");
    assert_eq!(records(&store), expected);
}

#[test]
fn a_restore_merges_as_documented() {
    let expected = json("conflicts.json");
    let store = Store::in_memory().unwrap();
    fill(&store, &expected["before"]);
    let preview = restore(&store, &fixture("conflicts.sudokubackup"));
    let summary = serde_json::to_value(preview.summary).unwrap();
    assert_eq!(summary, expected["summary"]);
    assert_eq!(records(&store), expected["after"]);
}

#[test]
fn files_that_are_no_backup_are_refused() {
    let refused = |name: &str| match OpenedBackup::open(&fixture(name), &mut go_on) {
        Err(BackupFailure::Format(error)) => error,
        other => panic!("{name}: {:?}", other.err()),
    };
    assert_eq!(refused("square.png"), BackupError::NotABackup);
    assert_eq!(
        refused("newer-version.sudokubackup"),
        BackupError::NewerVersion(2)
    );
    let folder = OpenedBackup::open(&fixture(""), &mut go_on);
    assert!(matches!(folder, Err(BackupFailure::Read(_))));
    let missing = OpenedBackup::open(&fixture("nowhere"), &mut go_on);
    assert!(matches!(missing, Err(BackupFailure::Read(_))));
}

#[test]
fn damaged_records_are_kept_and_counted() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("puzzles.sqlite3");
    let store = Store::open(&path).unwrap();
    for id in [
        "whole",
        "gap",
        "skewed",
        "no-timer",
        "no-header",
        "bad-puzzle",
    ] {
        let mut session = start(&store, id);
        for step in 0..5 {
            play(&store, &mut session, endless_move(step), START + step).unwrap();
        }
    }
    let photo = Photo {
        media_type: "image/png".into(),
        quarter_turns: Some(1),
        bytes: b"not a photo".to_vec(),
    };
    store
        .add_puzzle(puzzle("odd-photo").record(), Some(&photo))
        .unwrap();
    for sql in [
        "DELETE FROM moves WHERE attempt_id = 'gap' AND step = 2",
        "UPDATE attempts SET revision = 77 WHERE id = 'skewed'",
        "DELETE FROM timers WHERE attempt_id = 'no-timer'",
        "DELETE FROM attempts WHERE id = 'no-header'",
        "UPDATE puzzles SET clues = 'smudge' WHERE id = 'bad-puzzle-puzzle'",
    ] {
        tamper(&path, sql);
    }

    let file = folder.path().join("damaged.sudokubackup");
    let report = back_up(&store, &file);
    let expected = BackupReport {
        puzzles: 6,
        attempts: 2,
        photos: 0,
        damaged: 1,
        // Three broken attempts, a broken puzzle and the attempt that needs it.
        unreadable: 5,
        photos_left_out: 1,
    };
    assert_eq!(report, expected);
    let text = String::from_utf8_lossy(&fs::read(&file).unwrap()).into_owned();
    assert!(text.contains("smudge"), "what is left is in the file");

    let second = Store::in_memory().unwrap();
    let preview = restore(&second, &file);
    assert_eq!((preview.damaged, preview.unreadable), (1, 5));
    let skewed = second.attempt("skewed").unwrap();
    assert_eq!(skewed, store.attempt("skewed").unwrap());
    assert_eq!((skewed.revision, skewed.moves.len()), (77, 5));
    let library = second.library().unwrap();
    assert!(library.entries.iter().all(|entry| !entry.damaged()));
}

#[test]
fn a_record_beside_a_damaged_one_leaves_it_alone() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("puzzles.sqlite3");
    let store = Store::open(&path).unwrap();
    let mut session = start(&store, "a");
    play(&store, &mut session, endless_move(0), START).unwrap();
    let file = folder.path().join("a.sudokubackup");
    back_up(&store, &file);
    tamper(&path, "DELETE FROM moves");
    let before = everything(&path);

    let preview = restore(&store, &file);
    assert_eq!(preview.summary.attempts_beside, 1);
    let after = everything(&path);
    assert!(before.iter().all(|row| after.contains(row)));
    assert!(restore(&store, &file).summary.changes_nothing());

    tamper(&path, "DELETE FROM attempts WHERE id = 'a'");
    let leftovers = everything(&path);
    restore(&store, &file);
    assert_eq!(
        everything(&path),
        leftovers,
        "a lone timer still has the ID"
    );
}

#[test]
fn a_continued_attempt_gets_only_its_later_moves() {
    let folder = tempfile::tempdir().unwrap();
    let long = Store::in_memory().unwrap();
    let mut session = start(&long, "a");
    let early = folder.path().join("early.sudokubackup");
    let late = folder.path().join("late.sudokubackup");
    for step in 0..10 {
        if step == 4 {
            back_up(&long, &early);
        }
        play(&long, &mut session, endless_move(step), START + step * 50).unwrap();
    }
    back_up(&long, &late);

    let store = Store::in_memory().unwrap();
    restore(&store, &early);
    assert_eq!(store.attempt("a").unwrap().moves.len(), 4);
    assert_eq!(restore(&store, &late).summary.attempts_extended, 1);
    assert_eq!(&store.attempt("a").unwrap(), session.record());
    assert!(restore(&store, &early).summary.changes_nothing());

    let mut resumed = support::reopen(&store, "a");
    play(&store, &mut resumed, endless_move(3), START + 9_000).unwrap();
    assert_eq!(&store.attempt("a").unwrap(), resumed.record());
}

#[test]
fn a_collection_that_changed_after_the_preview_is_shown_again() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("puzzles.sqlite3");
    let store = Store::open(&path).unwrap();
    let backup = open(&fixture("everyday.sudokubackup"));
    let agreed = store.preview_restore(&backup, &mut go_on).unwrap();

    let other = Store::open(&path).unwrap();
    let mut weekend: PuzzleRecord =
        serde_json::from_value(json("everyday.json")["puzzles"]["weekend"].clone()).unwrap();
    weekend.name = "Mine".into();
    other.add_puzzle(&weekend, None).unwrap();
    let before = everything(&path);

    let Outcome::Changed(shown) = store.restore(&backup, &agreed, &mut go_on).unwrap() else {
        panic!("the player agreed to something else");
    };
    assert_eq!(shown.summary.puzzles_renamed, 1);
    assert_eq!(everything(&path), before);
    let outcome = store.restore(&backup, &shown, &mut go_on).unwrap();
    assert_eq!(outcome, Outcome::Restored(shown));
    assert_eq!(store.puzzle("weekend").unwrap().name, "Mine");
}

#[test]
fn cancelling_at_any_moment_leaves_nothing_behind() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("puzzles.sqlite3");
    let store = Store::open(&path).unwrap();
    start(&store, "mine");
    let before = everything(&path);
    let backup = open(&fixture("everyday.sudokubackup"));
    let agreed = store.preview_restore(&backup, &mut go_on).unwrap();
    // Steps are cancelled one later each time, until none is left to cancel.
    let cancelled_at = |mut left: usize, step: Option<Step>| {
        move |progress: Progress| {
            if step.is_none_or(|step| step == progress.step) {
                if left == 0 {
                    return ControlFlow::Break(());
                }
                left -= 1;
            }
            ControlFlow::Continue(())
        }
    };
    let mut cancels = 0;
    loop {
        match store.restore(&backup, &agreed, &mut cancelled_at(cancels, None)) {
            Err(BackupFailure::Cancelled) => assert_eq!(everything(&path), before),
            Ok(Outcome::Restored(_)) => break,
            other => panic!("{other:?}"),
        }
        cancels += 1;
    }
    assert_eq!(cancels, 9, "each of 8 records, and once before the save");

    let file = folder.path().join("backups/mine.sudokubackup");
    fs::create_dir(file.parent().unwrap()).unwrap();
    fs::write(&file, "an older backup").unwrap();
    for step in [Step::ReadingPuzzles, Step::AddingPhotos] {
        let cancelled = store.back_up(&file, MADE, &mut cancelled_at(1, Some(step)));
        assert!(matches!(cancelled, Err(BackupFailure::Cancelled)));
        assert_eq!(fs::read(&file).unwrap(), b"an older backup");
        assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);
    }
    back_up(&store, &file);
    assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);
    open(&file);
}

#[test]
fn a_file_changed_after_it_was_checked_restores_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("puzzles.sqlite3");
    let file = folder.path().join("changing.sudokubackup");
    let mut bytes = fs::read(fixture("everyday.sudokubackup")).unwrap();
    fs::write(&file, &bytes).unwrap();
    let store = Store::open(&path).unwrap();
    let backup = open(&file);
    let agreed = store.preview_restore(&backup, &mut go_on).unwrap();
    let photo = fs::read(fixture("square.png")).unwrap();
    let at = bytes.windows(photo.len()).position(|part| part == photo);
    bytes[at.unwrap() + 40] ^= 1;
    fs::write(&file, &bytes).unwrap();
    let refused = store.restore(&backup, &agreed, &mut go_on);
    assert!(matches!(refused, Err(BackupFailure::Format(_))));
    fs::write(&file, "").unwrap();
    let refused = store.restore(&backup, &agreed, &mut go_on);
    assert!(matches!(refused, Err(BackupFailure::Format(_))));
    assert_eq!(everything(&path), Vec::<Vec<Column>>::new());
}

#[test]
fn a_backup_that_cannot_be_written_says_why() {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::in_memory().unwrap();
    let nowhere = store.back_up(&folder.path().join("no/folder"), MADE, &mut go_on);
    assert!(matches!(nowhere, Err(BackupFailure::Write(_))));

    let file = folder.path().join("busy.sudokubackup");
    let blocker = fs::File::create(folder.path().join(".busy.sudokubackup.part")).unwrap();
    blocker.lock().unwrap();
    let busy = store.back_up(&file, MADE, &mut go_on);
    assert!(matches!(busy, Err(BackupFailure::InUse)));
    drop(blocker);
    // What a killed backup leaves behind does not stop the next one.
    back_up(&store, &file);
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
}

#[test]
fn a_backup_is_one_moment_while_play_goes_on() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("puzzles.sqlite3");
    let store = Store::open(&path).unwrap();
    let mut session = start(&store, "a");
    let other = Store::open(&path).unwrap();
    let file = folder.path().join("a.sudokubackup");
    let mut step = 0;
    let mut watch = |_| {
        play(&other, &mut session, endless_move(step), START + step).unwrap();
        step += 1;
        ControlFlow::Continue(())
    };
    let made = store.back_up(&file, MADE, &mut watch).unwrap();
    assert_eq!((made.report.attempts, made.report.damaged), (1, 0));
    assert!(session.record().moves.len() > 1);
    let second = Store::in_memory().unwrap();
    restore(&second, &file);
    assert_eq!(second.attempt("a").unwrap().moves.len(), 0);
}

#[test]
fn a_photo_is_turned_once_it_is_known_how() {
    let store = Store::in_memory().unwrap();
    restore(&store, &fixture("everyday.sudokubackup"));
    let turns = |store: &Store| store.photo("weekend").unwrap().unwrap().quarter_turns;
    store.set_photo_turns("weekend", 3).unwrap();
    assert_eq!(turns(&store), Some(3));
    store.set_photo_turns("weekend", 1).unwrap();
    assert_eq!(turns(&store), Some(3), "a known turn stays");
}

/// `puzzles` puzzles with two attempts of 100 moves each.
fn large_collection(store: &Store, puzzles: usize, photo: Option<usize>) {
    for number in 0..puzzles {
        let id = format!("{number:03}");
        let clues = puzzle(&id).clues().clone();
        let draft = DraftPuzzle::new(id.clone(), &format!("Puzzle {id}"), clues, START).unwrap();
        let puzzle = draft.finalize(START).unwrap();
        let photo = photo.map(|size| {
            let mut bytes = fs::read(fixture("square.jpg")).unwrap();
            let noise = (0..size as u32).map(|at| (at.wrapping_mul(2_654_435_761) >> 24) as u8);
            bytes.extend(noise.skip(bytes.len()).map(|byte| byte ^ number as u8));
            Photo {
                media_type: "image/jpeg".into(),
                quarter_turns: None,
                bytes,
            }
        });
        store.add_puzzle(puzzle.record(), photo.as_ref()).unwrap();
        for attempt in ["first", "second"] {
            let id = format!("{id}-{attempt}");
            let mut session = Session::new(id, &puzzle, START).unwrap();
            for step in 0..100 {
                let command = Command::SetEntry {
                    cell: cell(2 + step as usize % 2),
                    value: digit(1 + (step % 9) as u8),
                    check: true,
                };
                let context = CommandContext {
                    at: START + step * 900,
                    saved_timing: None,
                    focused_interval: None,
                    normalize_legacy_time: false,
                };
                let candidate = session.prepare(command, context).unwrap();
                session.accept(candidate).unwrap();
            }
            store.add_attempt(session.record()).unwrap();
        }
    }
}

const FILE: &str = "SUDOKU_TEST_FILE";
const BACKUP: &str = "SUDOKU_TEST_BACKUP";
const KILLS: &str = "SUDOKU_KILLS";

/// Does nothing unless started by the kill test.
#[test]
fn child() {
    let (Ok(file), Ok(backup)) = (env::var(FILE), env::var(BACKUP)) else {
        return;
    };
    let store = Store::open(Path::new(&file)).unwrap();
    let backup = open(Path::new(&backup));
    let agreed = store.preview_restore(&backup, &mut go_on).unwrap();
    std::io::stdout().write_all(b"\x07").unwrap();
    std::io::stdout().flush().unwrap();
    store.restore(&backup, &agreed, &mut go_on).unwrap();
    std::io::stdout().write_all(b"\x07").unwrap();
}

#[test]
fn a_killed_restore_is_all_there_or_not_at_all() {
    let kills: u32 = env::var(KILLS).map_or(25, |count| count.parse().unwrap());
    let folder = tempfile::tempdir().unwrap();
    let backup = folder.path().join("large.sudokubackup");
    let source = Store::in_memory().unwrap();
    large_collection(&source, 30, Some(300_000));
    back_up(&source, &backup);

    let original = folder.path().join("original.sqlite3");
    let store = Store::open(&original).unwrap();
    start(&store, "mine");
    drop(store);
    let before = everything(&original);
    let copy = folder.path().join("restored.sqlite3");
    fs::copy(&original, &copy).unwrap();
    let store = Store::open(&copy).unwrap();
    let begun = Instant::now();
    restore(&store, &backup);
    let duration = begun.elapsed();
    drop(store);
    let after = everything(&copy);
    assert!(after.len() > before.len() + 6_000, "{}", after.len());

    let mut kept = [0, 0];
    for round in 0..kills {
        let file = folder.path().join(format!("{round}.sqlite3"));
        fs::copy(&original, &file).unwrap();
        let mut child = process::Command::new(env::current_exe().unwrap())
            .args(["--exact", "child", "--nocapture", "--test-threads=1"])
            .env(FILE, &file)
            .env(BACKUP, &backup)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut output = child.stdout.take().unwrap();
        let mut byte = [0];
        while byte != *b"\x07" {
            output.read_exact(&mut byte).unwrap();
        }
        // Spread evenly from before the first write to after the last.
        thread::sleep(duration.mul_f64(1.3 * f64::from(round) / f64::from(kills)));
        child.kill().unwrap();
        child.wait().unwrap();
        let mut rest = Vec::new();
        output.read_to_end(&mut rest).unwrap();
        let acknowledged = rest.contains(&7);

        drop(Store::open(&file).unwrap());
        let found = everything(&file);
        let restored = found == after;
        assert!(
            restored || (found == before && !acknowledged),
            "round {round} left part of a restore"
        );
        kept[usize::from(restored)] += 1;
        for end in ["", "-wal", "-shm"] {
            let _ = fs::remove_file(folder.path().join(format!("{round}.sqlite3{end}")));
        }
    }
    println!(
        "{kills} kills during a restore of {duration:.0?}: {} as before, {} fully restored",
        kept[0], kept[1]
    );
}

/// Run alone, in a release build: `cargo test --release -p sudoku-store --test backup -- --ignored
/// --nocapture`.
#[test]
#[ignore = "a measurement, not a check"]
fn measure_200_puzzles() {
    for photo in [None, Some(2_000_000)] {
        let folder = tempfile::tempdir_in(env::current_dir().unwrap()).unwrap();
        let store = Store::open(&folder.path().join("from.sqlite3")).unwrap();
        large_collection(&store, 200, photo);
        let file = folder.path().join("large.sudokubackup");
        println!("photos: {}", photo.is_some());
        measured("make", || {
            back_up(&store, &file);
        });
        println!(
            "  file {:.1} MB",
            fs::metadata(&file).unwrap().len() as f64 / 1e6
        );
        drop(store);
        fs::remove_file(folder.path().join("from.sqlite3")).unwrap();
        let store = Store::open(&folder.path().join("to.sqlite3")).unwrap();
        let mut opened = None;
        measured("check and preview", || {
            let backup = open(&file);
            let agreed = store.preview_restore(&backup, &mut go_on).unwrap();
            opened = Some((backup, agreed));
        });
        let (backup, agreed) = opened.unwrap();
        measured("restore", || {
            store.restore(&backup, &agreed, &mut go_on).unwrap();
        });
    }
}

/// Prints the time and the most memory used beyond what was in use before. Linux only.
fn measured(name: &str, work: impl FnOnce()) {
    let memory = |field: &str| -> u64 {
        let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
        let line = status.lines().find(|line| line.starts_with(field));
        line.and_then(|line| line.split_whitespace().nth(1)?.parse().ok())
            .unwrap_or(0)
    };
    let _ = fs::write("/proc/self/clear_refs", "5");
    let before = memory("VmRSS");
    let begun = Instant::now();
    work();
    println!(
        "  {name}: {:.2} s, {} MB",
        begun.elapsed().max(Duration::from_millis(1)).as_secs_f64(),
        memory("VmHWM").saturating_sub(before) / 1000
    );
}

#[test]
fn a_restore_waits_its_turn() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("puzzles.sqlite3");
    let store = Store::open(&path).unwrap();
    let backup = open(&fixture("everyday.sudokubackup"));
    let agreed = store.preview_restore(&backup, &mut go_on).unwrap();
    let blocker = Connection::open(&path).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
    let busy = store.restore(&backup, &agreed, &mut go_on);
    assert!(matches!(busy, Err(BackupFailure::Store(StoreError::Busy))));
    drop(blocker);
    store.restore(&backup, &agreed, &mut go_on).unwrap();
}
