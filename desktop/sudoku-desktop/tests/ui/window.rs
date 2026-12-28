use std::{
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use rune::rune_json::Value;
use rune::{A11yAuditOptions, Env, Key, KeyEvent, Mods, Runtime};
use sudoku_core::{
    board::{Board, CellIndex, Digit},
    puzzle::{DraftPuzzle, FinalizedPuzzle},
    session::{Command, CommandContext, Session},
};
use sudoku_desktop::{State, app};
use sudoku_store::Store;
use tempfile::TempDir;

const FRAME: f64 = 1.0 / 60.0;
pub const SMALLEST: (f32, f32) = (820.0, 640.0);
pub const CLUES: &str =
    "530070000600195000098000060800060003400803001700020006060000280000419005000080079";
pub const SOLUTION: &str =
    "534678912672195348198342567859761423426853791713924856961537284287419635345286179";
pub const PHOTO: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/original.jpeg"
);

/// A folder for one test's puzzles, which outlives any window on it.
pub struct Home(TempDir);

impl Home {
    pub fn new() -> Self {
        Self(TempDir::new().unwrap())
    }

    pub fn database(&self) -> PathBuf {
        self.0.path().join("puzzles.sqlite3")
    }

    pub fn store(&self) -> Store {
        Store::open(&self.database()).unwrap()
    }

    pub fn open(&self) -> Window {
        self.open_sized((1_000.0, 760.0))
    }

    pub fn open_sized(&self, size: (f32, f32)) -> Window {
        let env = Env {
            system_dark: false,
            scale: 1.0,
        };
        let mut window = Window(app(Some(self.database())).headless_runtime(size, env));
        window.0.window_focus(true);
        window.settle();
        window
    }

    /// Saves a playable puzzle with one attempt that already has these entries.
    pub fn add_game(&self, id: &str, name: &str, entries: &[(usize, u8)]) {
        let store = self.store();
        let puzzle = finalized(id, name);
        let mut session = Session::new(format!("{id}-attempt"), &puzzle, 1).unwrap();
        for &(cell, value) in entries {
            let command = Command::EnterDigit {
                cell: CellIndex::new(cell).unwrap(),
                value: Digit::new(value).unwrap(),
                check: true,
            };
            let context = CommandContext {
                at: 2,
                saved_timing: None,
                focused_interval: None,
                normalize_legacy_time: false,
            };
            let candidate = session.prepare(command, context).unwrap();
            session.accept(candidate).unwrap();
        }
        store.add_game(puzzle.record(), session.record()).unwrap();
    }

    pub fn sql(&self, sql: &str) {
        let database = rusqlite::Connection::open(self.database()).unwrap();
        database.pragma_update(None, "foreign_keys", true).unwrap();
        assert!(database.execute(sql, []).unwrap() > 0, "{sql}");
    }

    pub fn add_draft(&self, id: &str, name: &str) {
        let clues = Board::parse(CLUES).unwrap();
        let draft = DraftPuzzle::new(id.into(), name, clues, 1).unwrap();
        self.store().add_puzzle(draft.record(), None).unwrap();
    }
}

fn finalized(id: &str, name: &str) -> FinalizedPuzzle {
    let clues = Board::parse(CLUES).unwrap();
    let draft = DraftPuzzle::new(id.into(), name, clues, 1).unwrap();
    draft.finalize(1).unwrap()
}

/// What is left to enter, in order.
pub fn missing_entries() -> Vec<(usize, u8)> {
    let cells = CLUES.bytes().zip(SOLUTION.bytes()).enumerate();
    cells
        .filter(|(_, (clue, _))| *clue == b'0')
        .map(|(cell, (_, digit))| (cell, digit - b'0'))
        .collect()
}

pub struct Window(pub Runtime<State>);

impl Window {
    pub fn settle(&mut self) {
        for _ in 0..4 {
            self.0.frame(FRAME);
        }
    }

    pub fn key(&mut self, key: Key) {
        self.chord(key, Mods::default());
    }

    pub fn chord(&mut self, key: Key, mods: Mods) {
        let event = KeyEvent { key, mods };
        self.0.key(event.clone());
        self.0.key_up(event);
        self.settle();
    }

    pub fn command(&mut self, key: char) {
        self.chord(Key::Command(key), primary());
    }

    pub fn type_text(&mut self, text: &str) {
        self.key(Key::Text(text.into()));
    }

    pub fn click(&mut self, key: &str) {
        let (x, y) = self.0.find(key).unwrap_or_else(|| panic!("no {key}"));
        self.0.pointer_down(x, y);
        self.0.pointer_up(x, y);
        self.settle();
    }

    /// Tabs until the control has the keyboard, as someone without a mouse would.
    pub fn tab_to(&mut self, key: &str) {
        for _ in 0..60 {
            if self.focused().as_deref() == Some(key) {
                return;
            }
            self.key(Key::Tab);
        }
        panic!("Tab never reached {key}, but {:?}", self.focused());
    }

    pub fn press(&mut self, key: &str) {
        self.tab_to(key);
        self.key(Key::Enter);
    }

    /// Runs frames until something slow in the background shows.
    pub fn wait_for(&mut self, key: &str) {
        for _ in 0..3_000 {
            self.settle();
            if self.shows(key) {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("{key} never appeared; {:?}", self.texts());
    }

    pub fn spoken(&mut self) -> Vec<String> {
        let said = self.0.take_announcements();
        said.into_iter().map(|(text, _)| text).collect()
    }

    pub fn nodes(&self) -> Vec<Value> {
        fn collect(node: &Value, found: &mut Vec<Value>) {
            found.push(node.clone());
            for child in node["children"].as_array().into_iter().flatten() {
                collect(child, found);
            }
        }
        let mut found = Vec::new();
        collect(&self.0.accessibility_json(), &mut found);
        found
    }

    pub fn shows(&self, key: &str) -> bool {
        self.0.find(key).is_some()
    }

    /// Left, top, width and height as laid out, scrolling included.
    pub fn rect(&self, key: &str) -> [f32; 4] {
        let mut elements = self.0.elements().into_iter();
        elements
            .find(|element| element.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("no {key}"))
            .rect
    }

    pub fn node(&self, key: &str) -> Value {
        let mut nodes = self.nodes().into_iter();
        nodes
            .find(|node| node["key"].as_str() == Some(key))
            .unwrap_or_else(|| panic!("no {key} in {:?}", self.texts()))
    }

    pub fn name(&self, key: &str) -> String {
        self.node(key)["name"].as_str().unwrap_or_default().into()
    }

    pub fn texts(&self) -> Vec<String> {
        let nodes = self.nodes();
        let names = nodes.iter().filter_map(|node| node["name"].as_str());
        names.map(Into::into).collect()
    }

    pub fn says(&self, text: &str) -> bool {
        self.texts().iter().any(|shown| shown.contains(text))
    }

    pub fn focused(&self) -> Option<String> {
        self.nodes()
            .iter()
            .find(|node| has_state(node, "focused"))
            .and_then(|node| node["key"].as_str().map(Into::into))
    }

    /// No unnamed control, duplicate name or lost focus.
    pub fn audit(&mut self) {
        // The photo takes focus so the arrow keys can scroll it, as in the web app.
        let options = A11yAuditOptions::new().allow_key("photo");
        let problems = self.0.a11y_audit_with(&options);
        assert!(problems.is_empty(), "{problems:?}");
        assert!(self.focused().is_some(), "nothing has the keyboard");
    }

    /// Every control lies inside the window.
    pub fn fits(&self, keys: &[&str]) {
        let (width, height) = SMALLEST;
        for key in keys {
            let [x, y, w, h] = self.rect(key);
            assert!(
                x >= 0.0 && y >= 0.0 && x + w <= width && y + h <= height,
                "{key} is at {x},{y} and {w} by {h}"
            );
        }
    }

    /// Walks the board with the arrow keys.
    pub fn go_to(&mut self, target: usize) {
        loop {
            let at = self.focused().expect("the board has the keyboard");
            let at: usize = at.strip_prefix("cell-").unwrap().parse().unwrap();
            self.key(match (target / 9, target % 9, at / 9, at % 9) {
                (row, _, from, _) if row > from => Key::Down,
                (row, _, from, _) if row < from => Key::Up,
                (_, column, _, from) if column > from => Key::Right,
                (_, column, _, from) if column < from => Key::Left,
                _ => return,
            });
        }
    }

    /// The text the app wants on the clipboard, which then takes it or not.
    pub fn copied(&mut self, accepted: bool) -> String {
        let request = self.0.take_copy_request().expect("nothing was copied");
        let text = request.content().text().to_owned();
        let answer = match accepted {
            true => Ok(()),
            false => Err(rune::CopyError::Failed("no clipboard".into())),
        };
        self.0.complete_copy(request.id().unwrap(), answer);
        self.settle();
        text
    }

    pub fn paste(&mut self, text: &str) {
        self.0.paste_content(rune::ClipboardContent::new(text));
        self.settle();
    }

    pub fn answer_file_dialog(&mut self, path: Option<&Path>) {
        assert!(self.0.file_dialog().is_some(), "no file dialog");
        let answer = path.map(Path::to_path_buf);
        self.0.resolve_file_dialog(answer).unwrap();
        self.settle();
    }
}

pub fn has_state(node: &Value, state: &str) -> bool {
    let states = node["states"].as_array().into_iter().flatten();
    states
        .into_iter()
        .any(|value| value.as_str() == Some(state))
}

pub fn primary() -> Mods {
    Mods {
        cmd: true,
        ctrl: !cfg!(target_os = "macos"),
        logo: cfg!(target_os = "macos"),
        ..Mods::default()
    }
}
