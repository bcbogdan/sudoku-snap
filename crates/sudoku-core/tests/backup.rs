use std::{fs, path::Path};

use proptest::prelude::*;
use serde_json::{Value, json};
use sudoku_core::{
    backup::{BackupError, Kept, Local, Placement, Reader, RestorePlan, Summary, Writer},
    record::{
        AttemptRecord,
        PuzzleStatus::{Draft, Ready},
    },
};

#[path = "support/collection.rs"]
mod collection;
#[path = "support/fixtures.rs"]
mod fixtures;
#[path = "support/samples.rs"]
mod samples;

use collection::{Collection, read};
use samples::{CLUES, EPOCH, Game, OTHER_CLUES, puzzle};

fn fixture(name: &str) -> Vec<u8> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../benchmarks/fixtures/backup");
    fs::read(folder.join(name)).unwrap()
}
fn restored(file: &[u8]) -> Collection {
    let mut collection = Collection::default();
    collection.restore(file).unwrap();
    collection
}

fn checksum(bytes: &[u8]) -> [u8; 4] {
    let mut crc = !0_u32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
    }
    (!crc).to_le_bytes()
}
/// Written from `docs/backup-format.md`, so the tests do not depend on the code they check.
fn block(kind: u8, json: &[u8], data: &[u8]) -> Vec<u8> {
    let mut bytes = vec![kind];
    bytes.extend((json.len() as u32).to_le_bytes());
    bytes.extend((data.len() as u32).to_le_bytes());
    bytes.extend(json);
    bytes.extend(data);
    bytes.extend(checksum(&bytes));
    bytes
}
/// Kind, record and photo.
type Block<'a> = (u8, Value, &'a [u8]);
fn file(blocks: &[Block]) -> Vec<u8> {
    let mut bytes = b"\x89SUDOKU\n\x01\0\0\0".to_vec();
    for (kind, json, data) in blocks {
        bytes.extend(block(*kind, json.to_string().as_bytes(), data));
    }
    bytes
}
fn header() -> Block<'static> {
    (b'H', json!({ "createdAt": EPOCH }), &[])
}
fn end(puzzles: usize, photos: usize, attempts: usize) -> Block<'static> {
    let counts = json!({
        "puzzles": puzzles, "photos": photos, "attempts": attempts, "unreadable": 0
    });
    (b'E', counts, &[])
}
fn ready() -> Value {
    serde_json::to_value(puzzle("p", "Puzzle", CLUES, Ready)).unwrap()
}
fn packed(moves: Value) -> Value {
    json!({ "id": "a", "puzzleId": "p", "startedAt": EPOCH, "activeMs": 9000, "moves": moves })
}

#[test]
fn everyday_fixture_restores_exactly_and_is_still_written_the_same() {
    let bytes = fixture("everyday.sudokubackup");
    let expected: Collection = serde_json::from_slice(&fixture("everyday.json")).unwrap();
    let contents = read(&bytes).unwrap();
    assert_eq!(contents.created_at, EPOCH);
    assert_eq!(contents.counts.unreadable, 1);
    assert_eq!(contents.puzzles.iter().filter(|p| !p.whole).count(), 1);
    let damaged = (0..contents.attempt_count()).filter(|&i| !contents.attempt_is_whole(i));
    assert_eq!(damaged.count(), 1);
    assert_eq!(restored(&bytes), expected);
    assert_eq!(expected, fixtures::everyday());
    assert_eq!(expected.back_up(EPOCH, &fixtures::UNREADABLE), bytes);
}

#[test]
fn conflicts_fixture_gives_the_documented_result() {
    let expected: Value = serde_json::from_slice(&fixture("conflicts.json")).unwrap();
    let mut device: Collection = serde_json::from_value(expected["before"].clone()).unwrap();
    let before = device.clone();
    let bytes = fixture("conflicts.sudokubackup");
    let (here, elsewhere) = fixtures::conflicting();
    assert_eq!(before, here);
    assert_eq!(elsewhere.back_up(EPOCH, &[]), bytes);
    let summary = device.restore(&bytes).unwrap();
    assert_eq!(serde_json::to_value(summary).unwrap(), expected["summary"]);
    assert_eq!(serde_json::to_value(&device).unwrap(), expected["after"]);

    for (id, puzzle) in &before.puzzles {
        assert_eq!(&device.puzzles[id], puzzle, "existing puzzles never change");
    }
    for (id, attempt) in &before.attempts {
        assert!(
            device.attempts[id].moves.starts_with(&attempt.moves),
            "existing moves never change"
        );
    }

    let after = device.clone();
    let again = device.restore(&bytes).unwrap();
    assert!(again.changes_nothing(), "{again:?}");
    assert_eq!(device, after);
}

#[test]
fn empty_and_newer_files_are_told_apart() {
    assert_eq!(
        restored(&fixture("empty.sudokubackup")),
        Collection::default()
    );
    let newer = read(&fixture("newer-version.sudokubackup")).unwrap_err();
    assert_eq!(newer, BackupError::NewerVersion(2));
    for other in [&b""[..], b"PK\x03\x04", b"{\"puzzles\":[]}   "] {
        assert_eq!(read(other).unwrap_err(), BackupError::NotABackup);
    }
}

#[test]
fn every_truncation_and_every_changed_byte_is_refused() {
    let bytes = fixture("everyday.sudokubackup");
    for length in 1..bytes.len() {
        assert_eq!(
            read(&bytes[..length]).unwrap_err(),
            BackupError::Incomplete,
            "cut to {length}"
        );
    }
    for at in 0..bytes.len() {
        let mut changed = bytes.clone();
        changed[at] ^= 0x10;
        assert!(read(&changed).is_err(), "changed byte {at}");
    }
    let mut longer = bytes;
    longer.push(0);
    assert!(read(&longer).is_err());
}

#[test]
fn a_missing_block_is_noticed() {
    let mut bytes = file(&[header(), (b'P', ready(), &[])]);
    assert_eq!(read(&bytes).unwrap_err(), BackupError::Incomplete);
    let complete = file(&[end(2, 0, 0)]);
    bytes.extend(&complete[12..]);
    assert_eq!(
        read(&bytes).unwrap_err(),
        BackupError::Damaged("missing records")
    );
}

#[test]
fn well_formed_blocks_with_invalid_records_are_refused() {
    let png = fixture("square.png");
    let owner = json!({ "puzzleId": "p", "type": "image/png" });
    let puzzle_block = || (b'P', ready(), &[][..]);
    let photo = |json: Value, data| vec![puzzle_block(), (b'I', json, data)];
    let attempt = |moves| vec![puzzle_block(), (b'A', packed(moves), &[][..])];
    let with = |field: &str, value: Value| {
        let mut record = ready();
        record[field] = value;
        vec![(b'P', record, &[][..])]
    };
    let cases: Vec<(&str, Vec<Block>)> = vec![
        ("second header", vec![header()]),
        ("unknown block", vec![(b'Z', json!({}), &[])]),
        ("repeated puzzle", vec![puzzle_block(), puzzle_block()]),
        ("unknown field", with("image", json!("x"))),
        ("empty ID", with("id", json!(""))),
        ("huge name", with("name", json!("x".repeat(5000)))),
        ("impossible clues", with("clues", json!(vec![1; 81]))),
        ("short board", with("clues", json!([1, 2, 3]))),
        ("unsafe time", with("createdAt", json!(u64::MAX))),
        ("fractional time", with("createdAt", json!(1.5))),
        ("photo of nothing", vec![(b'I', owner.clone(), &png[..])]),
        (
            "two photos",
            vec![
                puzzle_block(),
                (b'I', owner.clone(), &png[..]),
                (b'I', owner.clone(), &png[..]),
            ],
        ),
        ("web page as photo", photo(owner.clone(), b"<html></html>")),
        (
            "drawing as photo",
            photo(owner.clone(), b"<svg onload='x()'/>"),
        ),
        (
            "page type",
            photo(json!({ "puzzleId": "p", "type": "text/html" }), &png),
        ),
        ("attempt of nothing", vec![(b'A', packed(json!([])), &[])]),
        ("move of a clue", attempt(json!([[0, 0, 1, EPOCH, 1]]))),
        ("unknown move", attempt(json!([[4, 2, 1, EPOCH, 1]]))),
        ("undo of nothing", attempt(json!([[3, 2, 0, EPOCH, 1]]))),
        ("wrong flag", attempt(json!([[1, 2, 4, EPOCH, 1]]))),
        ("empty note", attempt(json!([[2, 2, 0, EPOCH, 1]]))),
        ("time backwards", attempt(json!([[0, 2, 4, 1, 1]]))),
        ("outside the board", attempt(json!([[0, 81, 4, EPOCH, 1]]))),
    ];
    for (name, mut blocks) in cases {
        let puzzles = blocks.iter().filter(|block| block.0 == b'P').count();
        let photos = blocks.iter().filter(|block| block.0 == b'I').count();
        let attempts = blocks.iter().filter(|block| block.0 == b'A').count();
        blocks.insert(0, header());
        blocks.push(end(puzzles, photos, attempts));
        let error = read(&file(&blocks)).expect_err(name);
        assert!(
            matches!(error, BackupError::Damaged(_)),
            "{name}: {error:?}"
        );
    }
    let valid = [
        header(),
        (b'P', ready(), &[][..]),
        (b'A', packed(json!([[0, 2, 4, EPOCH, 1]])), &[]),
        (b'I', owner, &png),
        end(1, 1, 1),
    ];
    assert_eq!(restored(&file(&valid)).attempts["a"].moves.len(), 1);
}

#[test]
fn a_claimed_size_is_refused_before_anything_that_big_is_requested() {
    for lengths in [[u32::MAX, 0], [0, u32::MAX], [40 << 20, 0]] {
        let mut bytes = file(&[header()]);
        bytes.push(b'P');
        bytes.extend(lengths.iter().flat_map(|length| length.to_le_bytes()));
        let mut reader = Reader::new(1 << 40);
        let mut at = 0;
        let refused = loop {
            let count = reader.needs().expect("the claim is refused first");
            assert!(count < 1000, "asked for {count} bytes");
            if let Err(error) = reader.supply(&bytes[at..at + count]) {
                break error;
            }
            at += count;
        };
        assert_eq!(refused, BackupError::Damaged("oversized block"));
        assert!(reader.finish().is_err());
    }
}

#[test]
fn damaged_records_are_kept_as_far_as_the_apps_can_use_them() {
    let (mut writer, _) = Writer::start(EPOCH).unwrap();
    let saved = puzzle("p", "Puzzle", CLUES, Ready);
    assert_eq!(writer.puzzle(&saved).unwrap().1, Kept::Whole);
    let whole = Game::new("whole", &saved).enter(2, 4).enter(3, 6).record();
    let mut gap = whole.clone();
    gap.id = "gap".into();
    gap.moves.remove(0);
    let json = |record: &AttemptRecord| serde_json::to_string(record).unwrap();
    let mut saved_as = |id: &str, text: &str| writer.saved_attempt(id, text).unwrap().1;
    assert_eq!(saved_as("whole", &json(&whole)), Kept::Whole);
    assert_eq!(saved_as("gap", &json(&gap)), Kept::AsSaved);
    assert_eq!(saved_as("text", "not even JSON"), Kept::Unreadable);
    let orphan = json(&whole).replace("\"p\"", "\"gone\"");
    assert_eq!(saved_as("orphan", &orphan), Kept::Unreadable);
    assert_eq!(writer.saved_puzzle("q", "{}").unwrap().1, Kept::Unreadable);
    let (_, counts) = writer.finish().unwrap();
    assert_eq!((counts.attempts, counts.unreadable), (2, 3));
}

#[test]
fn photos_that_changed_after_the_check_are_refused() {
    let bytes = fixture("everyday.sudokubackup");
    let contents = read(&bytes).unwrap();
    let photo = contents.puzzles.iter().find_map(|p| p.photo.clone());
    let photo = photo.unwrap();
    let mut block = bytes[photo.offset as usize..][..photo.length].to_vec();
    assert!(photo.open(&block).is_ok());
    assert!(photo.open(&block[1..]).is_err());
    *block.last_mut().unwrap() ^= 1;
    assert!(photo.open(&block).is_err());
}

#[test]
fn a_newer_backup_of_another_continuation_extends_the_copy_made_earlier() {
    let saved = puzzle("p", "Puzzle", CLUES, Ready);
    let game = |more: fn(&mut Game)| {
        let mut game = Game::new("a", &saved);
        more(game.enter(2, 4));
        Collection::with(vec![saved.clone()], vec![game.record()])
    };
    let mut device = game(|g| _ = g.enter(3, 6));
    let first = game(|g| _ = g.enter(5, 8)).back_up(EPOCH, &[]);
    let later = game(|g| _ = g.enter(5, 8).enter(6, 9).enter(7, 1)).back_up(EPOCH, &[]);

    assert_eq!(device.restore(&first).unwrap().attempts_beside, 1);
    assert_eq!(device.restore(&later).unwrap().attempts_extended, 1);
    assert_eq!(device.attempts.len(), 2);
    // The older file has nothing to add any more, and must not take moves away.
    assert!(device.restore(&first).unwrap().changes_nothing());
    let lengths: Vec<_> = device.attempts.values().map(|a| a.moves.len()).collect();
    assert!(lengths.contains(&2) && lengths.contains(&4), "{lengths:?}");
}

#[test]
fn the_longer_time_is_kept_until_the_backup_has_a_finished_game() {
    let saved = puzzle("p", "Puzzle", CLUES, Ready);
    let mut local = Game::new("a", &saved).enter(2, 4).record();
    local.active_ms = Some(9_000_000);
    let playing = Game::new("a", &saved).enter(2, 4).enter(3, 6).record();
    let finished = Game::new("a", &saved).enter(2, 4).solve().record();
    let extended = |backup: &AttemptRecord| {
        let mut device = Collection::with(vec![saved.clone()], vec![local.clone()]);
        let file = Collection::with(vec![saved.clone()], vec![backup.clone()]).back_up(EPOCH, &[]);
        device.restore(&file).unwrap();
        assert!(device.restore(&file).unwrap().changes_nothing());
        device.attempts["a"].clone()
    };
    assert_eq!(extended(&playing).active_ms, Some(9_000_000));
    assert_eq!(extended(&playing).moves, playing.moves);
    assert_eq!(extended(&finished), finished);
}

#[test]
fn something_unreadable_on_the_device_is_left_alone() {
    let saved = puzzle("p", "Puzzle", CLUES, Ready);
    let attempt = Game::new("a", &saved).enter(2, 4).record();
    let file = Collection::with(vec![saved], vec![attempt]).back_up(EPOCH, &[]);
    let contents = read(&file).unwrap();
    let mut plan = RestorePlan::default();
    let Placement::LookUp(puzzle_id) = plan.puzzle(&contents, 0, "p", Local::Unreadable) else {
        panic!("the ID is taken")
    };
    assert!(matches!(
        plan.puzzle(&contents, 0, &puzzle_id, Local::Missing),
        Placement::Add(_)
    ));
    let Placement::LookUp(id) = plan.attempt(&contents, 0, "a", Local::Unreadable) else {
        panic!("the ID is taken")
    };
    let Placement::Add(added) = plan.attempt(&contents, 0, &id, Local::Missing) else {
        panic!("the new ID is free")
    };
    assert_eq!((added.id, added.puzzle_id), (id, puzzle_id));
}

#[test]
fn a_backup_holding_both_continuations_plans_the_same_with_and_without_saving() {
    let saved = puzzle("p", "Puzzle", CLUES, Ready);
    let mut here = Collection::with(
        vec![saved.clone()],
        vec![Game::new("a", &saved).enter(2, 4).enter(3, 6).record()],
    );
    let elsewhere = Game::new("a", &saved).enter(2, 4).enter(5, 8).record();
    let there = Collection::with(vec![saved.clone()], vec![elsewhere.clone()]);
    // The copy this device would make is already in the file under the ID it would get.
    let mut probe = here.clone();
    probe.restore(&there.back_up(EPOCH, &[])).unwrap();
    let copy = probe
        .attempts
        .values()
        .find(|a| a.id != "a")
        .unwrap()
        .clone();
    let both = Collection::with(vec![saved], vec![elsewhere, copy]).back_up(EPOCH, &[]);

    let contents = read(&both).unwrap();
    let mut preview = RestorePlan::default();
    for index in 0..contents.puzzles.len() {
        let id = contents.puzzles[index].record.id.clone();
        let local = here.puzzles.get(&id).map_or(Local::Missing, Local::Saved);
        let _ = preview.puzzle(&contents, index, &id, local);
    }
    for index in 0..contents.attempt_count() {
        let mut id = contents.attempt_id(index).to_owned();
        while let Placement::LookUp(next) = preview.attempt(
            &contents,
            index,
            &id,
            here.attempts.get(&id).map_or(Local::Missing, Local::Saved),
        ) {
            id = next;
        }
    }
    assert_eq!(preview.summary(), here.restore(&both).unwrap());
    assert_eq!(here.attempts.len(), 2);
}

/// Cell, value and what to do: enter, note, erase or undo.
fn commands() -> impl Strategy<Value = Vec<(usize, u8, u8)>> {
    prop::collection::vec((0..81_usize, 1..=9_u8, 0..5_u8), 0..60)
}
fn play(id: &str, clues: &str, commands: &[(usize, u8, u8)], finish: bool) -> AttemptRecord {
    let puzzle = puzzle("p", "Puzzle", clues, Ready);
    let mut game = Game::new(id, &puzzle);
    for &(cell, value, action) in commands {
        if game.record().completed_at.is_some() {
            break;
        }
        match action {
            0 | 1 => game.enter(cell, value),
            2 => game.note(cell, value),
            3 => game.enter(cell, 0),
            _ => game.undo(),
        };
    }
    if finish {
        game.solve();
    }
    game.record()
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 128, ..ProptestConfig::default() })]

    #[test]
    fn any_game_survives_a_round_trip(moves in commands(), finish: bool, draft: bool) {
        let mut collection = Collection::with(
            vec![
                puzzle("p", "Puzzle", CLUES, Ready),
                puzzle("q", "Other", OTHER_CLUES, if draft { Draft } else { Ready }),
            ],
            vec![play("a", CLUES, &moves, finish)],
        );
        let file = collection.back_up(EPOCH, &[]);
        prop_assert_eq!(&restored(&file), &collection);
        prop_assert!(read(&file).unwrap().attempt_is_whole(0));
        let before = collection.clone();
        prop_assert!(collection.restore(&file).unwrap().changes_nothing());
        prop_assert_eq!(collection, before);
    }

    #[test]
    fn restoring_never_loses_a_move_from_either_side(
        shared in commands(), here in commands(), there in commands(), finish: bool,
    ) {
        let join = |more: &[(usize, u8, u8)]| [&shared[..], more].concat();
        let puzzles = || vec![puzzle("p", "Puzzle", CLUES, Ready)];
        let local = play("a", CLUES, &join(&here), false);
        let saved = play("a", CLUES, &join(&there), finish);
        let mut device = Collection::with(puzzles(), vec![local.clone()]);
        let file = Collection::with(puzzles(), vec![saved.clone()]).back_up(EPOCH, &[]);
        device.restore(&file).unwrap();
        prop_assert!(device.attempts["a"].moves.starts_with(&local.moves));
        prop_assert!(device.attempts.values().any(|a| a.moves.starts_with(&saved.moves)));
        let after = device.clone();
        prop_assert_eq!(device.restore(&file).unwrap(), Summary {
            puzzles_present: 1, attempts_present: 1, ..Summary::default()
        });
        prop_assert_eq!(device, after);
    }

    #[test]
    fn arbitrary_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..600)) {
        prop_assert!(read(&bytes).is_err());
        let mut signed = b"\x89SUDOKU\n\x01\0\0\0".to_vec();
        signed.extend(&bytes);
        prop_assert!(read(&signed).is_err());
    }

    /// Recomputes the checksums, so that damage reaches the checks behind them.
    #[test]
    fn altered_records_with_valid_checksums_never_panic(
        edits in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..4),
        dropped in prop::option::of(any::<prop::sample::Index>()),
    ) {
        let original = fixture("everyday.sudokubackup");
        let mut blocks = Vec::new();
        let mut at = 12;
        while at < original.len() {
            let length = |from: usize| {
                u32::from_le_bytes(original[from..from + 4].try_into().unwrap()) as usize
            };
            let (json, data) = (length(at + 1), length(at + 5));
            let body = at + 9;
            blocks.push((
                original[at],
                original[body..body + json].to_vec(),
                &original[body + json..body + json + data],
            ));
            at = body + json + data + 4;
        }
        for (place, byte) in edits {
            let count = blocks.len();
            let json = &mut blocks[place.index(count)].1;
            let at = place.index(json.len());
            // Digits and punctuation keep more of the changes readable as JSON.
            json[at] = b"0123456789,[]{}\":-tfn"[usize::from(byte) % 21];
        }
        if let Some(dropped) = dropped {
            blocks.remove(dropped.index(blocks.len()));
        }
        let mut bytes = original[..12].to_vec();
        for (kind, json, data) in &blocks {
            bytes.extend(block(*kind, json, data));
        }
        if let Ok(contents) = read(&bytes) {
            for index in 0..contents.attempt_count() {
                let _ = contents.attempt(index);
            }
            let mut device: Collection =
                serde_json::from_slice(&fixture("everyday.json")).unwrap();
            device.restore(&bytes).unwrap();
            let after = device.clone();
            prop_assert!(device.restore(&bytes).unwrap().changes_nothing());
            prop_assert_eq!(device, after);
        }
    }
}
