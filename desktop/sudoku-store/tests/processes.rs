//! Several processes on one file, and processes killed while they save.
//!
//! The children are this same test binary, asked to run only `child`.

mod support;

use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use sudoku_store::{Store, StoreError};
use support::{START, endless_move, play, reopen, start};

const FILE: &str = "SUDOKU_TEST_FILE";
const JOB: &str = "SUDOKU_TEST_JOB";
/// Set higher for a longer run: `SUDOKU_KILLS=2000 cargo test --release -p sudoku-store kill`.
const KILLS: &str = "SUDOKU_KILLS";

fn spawn(file: &Path, job: &str) -> Child {
    Command::new(env::current_exe().unwrap())
        .args(["--exact", "child", "--nocapture", "--test-threads=1"])
        .env(FILE, file)
        .env(JOB, job)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}

/// Does nothing unless started by `spawn`.
#[test]
fn child() {
    let (Ok(file), Ok(job)) = (env::var(FILE), env::var(JOB)) else {
        return;
    };
    let store = Store::open(Path::new(&file)).unwrap();
    match job.as_str() {
        "endless" => play_until_killed(&store),
        "shared" => play_shared(&store),
        id => {
            let mut session = start(&store, id);
            for step in 0..100 {
                play(&store, &mut session, endless_move(step), START + step).unwrap();
            }
        }
    }
}

/// Says which move is saved only after it is, as the app shows a move only after it is saved.
fn play_until_killed(store: &Store) {
    let mut session = reopen(store, "a");
    let mut output = std::io::stdout();
    loop {
        let step = session.record().revision;
        play(store, &mut session, endless_move(step), START + step * 10).unwrap();
        writeln!(output, "saved {}", session.record().revision).unwrap();
        output.flush().unwrap();
    }
}

/// Plays 50 moves on an attempt other processes are playing too.
fn play_shared(store: &Store) {
    let mut session = reopen(store, "shared");
    let mut played = 0;
    while played < 50 {
        let step = session.record().revision;
        match play(store, &mut session, endless_move(step), START + step) {
            Ok(()) if session.record().revision > step => played += 1,
            Ok(()) => panic!("this move always changes something"),
            Err(StoreError::Changed) => session = reopen(store, "shared"),
            Err(error) => panic!("{error}"),
        }
    }
}

#[test]
fn killed_processes_lose_no_saved_move() {
    let kills = env::var(KILLS).map_or(40, |count| count.parse().unwrap());
    let folder = tempfile::tempdir().unwrap();
    let mut file = folder.path().join("0.sqlite3");
    let mut acknowledged = 0;
    let mut unacknowledged = 0;
    for round in 0..kills {
        // A fresh file now and then keeps the history, and so the test, short.
        if round % 20 == 0 {
            fs::remove_file(&file).ok();
            file = folder.path().join(format!("{round}.sqlite3"));
            start(&Store::open(&file).unwrap(), "a");
        }
        let before = Store::open(&file).unwrap().attempt("a").unwrap().revision;
        let mut child = spawn(&file, "endless");
        let output = BufReader::new(child.stdout.take().unwrap());
        let reader = thread::spawn(move || {
            let lines = output.lines().map_while(Result::ok);
            lines
                .filter_map(|line| line.rsplit_once("saved ")?.1.parse::<u64>().ok())
                .last()
        });
        // Spread over the start, the first moves and steady play.
        thread::sleep(Duration::from_micros(round * 7_919 % 60_000));
        child.kill().unwrap();
        child.wait().unwrap();
        let last = reader.join().unwrap().unwrap_or(before);

        let store = Store::open(&file).unwrap();
        let saved = reopen(&store, "a").record().revision;
        assert!(
            saved == last || saved == last + 1,
            "round {round}: said {last}, kept {saved}"
        );
        acknowledged += last - before;
        unacknowledged += saved - last;
    }
    assert!(kills == 0 || acknowledged > 0, "nothing was ever saved");
    println!(
        "{kills} kills, {acknowledged} moves acknowledged and all kept, \
         {unacknowledged} more kept that were saved but not yet acknowledged"
    );
}

#[test]
fn processes_share_one_file() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("puzzles.sqlite3");
    // None of these files exist yet, so the children also race to create them.
    let children: Vec<_> = (0..6).map(|n| spawn(&file, &format!("own-{n}"))).collect();
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }
    let store = Store::open(&file).unwrap();
    assert_eq!(store.library().unwrap().entries.len(), 6);
    for n in 0..6 {
        assert_eq!(reopen(&store, &format!("own-{n}")).record().revision, 100);
    }

    start(&store, "shared");
    let children: Vec<_> = (0..4).map(|_| spawn(&file, "shared")).collect();
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }
    assert_eq!(reopen(&store, "shared").record().revision, 200);
}

#[test]
fn a_move_costs_the_same_however_long_the_history() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("puzzles.sqlite3");
    let log = folder.path().join("puzzles.sqlite3-wal");
    let store = Store::open(&file).unwrap();
    let admin = rusqlite::Connection::open(&file).unwrap();
    let mut session = start(&store, "a");
    let mut costs = Vec::new();
    for length in [50, 200, 1_000] {
        while session.record().revision < length {
            let step = session.record().revision;
            play(&store, &mut session, endless_move(step), START + step * 10).unwrap();
        }
        admin
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
            .unwrap();
        let begun = Instant::now();
        for step in length..length + 20 {
            play(&store, &mut session, endless_move(step), START + step * 10).unwrap();
        }
        let written = fs::metadata(&log).unwrap().len() / 20;
        println!(
            "after {length} moves: {written} bytes and {:.2?} a move",
            begun.elapsed() / 20
        );
        costs.push(written);
    }
    assert!(
        costs.iter().all(|&cost| cost < costs[0] * 3 / 2),
        "{costs:?}"
    );
}
