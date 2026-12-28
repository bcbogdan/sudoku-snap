//! The collections behind `benchmarks/fixtures/backup`.
use super::{
    collection::Collection,
    samples::{CLUES, EPOCH, Game, OTHER_CLUES, puzzle},
};
use sudoku_core::{
    board::{Board, CellIndex},
    record::PuzzleStatus::{Draft, Ready},
};

pub const UNREADABLE: [(&str, &str); 1] = [(
    "unreadable-attempt",
    r#"{"id":"unreadable-attempt","puzzleId":"weekend","moves":"lost"}"#,
)];

/// One of everything the web app can save.
pub fn everyday() -> Collection {
    let mut weekend = puzzle("weekend", "Weekend puzzle", CLUES, Ready);
    weekend.revision = 3;
    weekend.share_key = Some(format!("[\"{CLUES}\",\"Before renaming\"]"));

    let mut draft = puzzle("draft", "Café 🧩 数独", CLUES, Draft);
    draft.clues = Board::parse(&format!("55{}", &CLUES[2..])).unwrap();
    draft.uncertain = vec![CellIndex::new(1).unwrap(), CellIndex::new(40).unwrap()];

    // The clock went back between creating and renaming this one.
    let mut skewed = puzzle("skewed-clock", "Skewed clock", OTHER_CLUES, Ready);
    skewed.updated_at = EPOCH - 5;

    let playing = Game::new("playing", &weekend)
        .note(2, 1)
        .note(2, 4)
        .enter(3, 9)
        .undo()
        .undo()
        .enter(2, 4)
        .enter(2, 0)
        .record();
    let finished = Game::new("finished", &weekend).enter(2, 1).solve().record();
    let untouched = Game::new("untouched", &skewed).record();
    let mut without_timer = Game::new("before-timers", &weekend).enter(2, 4).record();
    without_timer.active_ms = None;
    without_timer.last_active_end = None;
    let mut damaged = Game::new("damaged", &weekend)
        .enter(2, 4)
        .enter(3, 6)
        .enter(5, 8)
        .record();
    damaged.moves.remove(1);

    let mut collection = Collection::with(
        vec![weekend, draft, skewed],
        vec![playing, finished, untouched, without_timer, damaged],
    );
    let photo = |media_type: &str, bytes: &[u8]| (media_type.to_owned(), bytes.to_vec());
    let png = include_bytes!("../../../../benchmarks/fixtures/backup/square.png");
    let jpeg = include_bytes!("../../../../benchmarks/fixtures/backup/square.jpg");
    let photos = &mut collection.photos;
    photos.insert("weekend".into(), photo("image/png", png));
    // Browsers name the type after the file's extension, so it can differ from the contents.
    photos.insert("draft".into(), photo("image/webp", jpeg));
    collection
}

/// What a device has, and what a backup made on another one has.
pub fn conflicting() -> (Collection, Collection) {
    let shared = puzzle("shared", "Name in the backup", CLUES, Ready);
    let edited = puzzle("edited", "Edited draft", CLUES, Draft);
    let confirmed = puzzle("confirmed", "Confirmed elsewhere", CLUES, Ready);
    let new = puzzle("new", "Only in the backup", OTHER_CLUES, Ready);

    let game = |id: &str, puzzle, more: fn(&mut Game)| {
        let mut game = Game::new(id, puzzle);
        game.enter(2, 4).note(3, 6).note(3, 2);
        more(&mut game);
        game.record()
    };
    let mut damaged = game("damaged-here", &shared, |_| {});
    damaged.moves.remove(0);

    let mut shared_here = shared.clone();
    shared_here.name = "Name on the device".into();
    let mut edited_here = edited.clone();
    edited_here.clues = Board::parse(OTHER_CLUES).unwrap();
    let mut confirmed_here = confirmed.clone();
    confirmed_here.status = Draft;
    let here = Collection::with(
        vec![shared_here, edited_here, confirmed_here],
        vec![
            game("same", &shared, |_| {}),
            game("further-here", &shared, |g| _ = g.enter(5, 8)),
            game("further-in-backup", &shared, |_| {}),
            game("finished-in-backup", &shared, |_| {}),
            game("different", &shared, |g| _ = g.enter(5, 8)),
            damaged,
        ],
    );
    let backup = Collection::with(
        vec![shared.clone(), edited, confirmed.clone(), new.clone()],
        vec![
            game("same", &shared, |_| {}),
            game("further-here", &shared, |_| {}),
            game("further-in-backup", &shared, |g| _ = g.enter(5, 8).undo()),
            game("finished-in-backup", &shared, |g| _ = g.solve()),
            game("different", &shared, |g| _ = g.enter(6, 9)),
            game("damaged-here", &shared, |_| {}),
            game("on-confirmed", &confirmed, |_| {}),
            game("on-new", &new, |_| {}),
        ],
    );
    (here, backup)
}
