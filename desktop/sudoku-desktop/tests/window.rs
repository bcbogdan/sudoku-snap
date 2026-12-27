//! Drives the whole app without a window: input, focus and the accessibility tree.

use std::{thread, time::Duration};

use rune::rune_json::Value;
use rune::{ClipboardContent, ClipboardImage, Env, Key, KeyEvent, Mods, Runtime, a11y::Action};
use sudoku_desktop::{State, app};

const FRAME: f64 = 1.0 / 60.0;

struct Window(Runtime<State>);

impl Window {
    fn open() -> Self {
        let env = Env {
            system_dark: false,
            scale: 1.0,
        };
        let mut window = Self(app().headless_runtime((980.0, 720.0), env));
        window.0.window_focus(true);
        window.settle();
        window
    }

    fn settle(&mut self) {
        for _ in 0..3 {
            self.0.frame(FRAME);
        }
    }

    fn key(&mut self, key: Key) {
        self.chord(key, Mods::default());
    }

    fn chord(&mut self, key: Key, mods: Mods) {
        self.0.key(KeyEvent { key, mods });
        self.settle();
    }

    fn type_text(&mut self, text: &str) {
        self.key(Key::Text(text.into()));
    }

    fn click(&mut self, key: &str) {
        let (x, y) = self.0.find(key).unwrap_or_else(|| panic!("no {key}"));
        self.0.pointer_down(x, y);
        self.0.pointer_up(x, y);
        self.settle();
    }

    fn spoken(&mut self) -> Vec<String> {
        let said = self.0.take_announcements();
        said.into_iter().map(|(text, _)| text).collect()
    }

    fn nodes(&self) -> Vec<Value> {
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

    fn node(&self, key: &str) -> Value {
        self.nodes()
            .into_iter()
            .find(|node| node["key"].as_str() == Some(key))
            .unwrap_or_else(|| panic!("no {key}"))
    }

    fn name(&self, key: &str) -> String {
        self.node(key)["name"].as_str().unwrap_or_default().into()
    }

    fn focused(&self) -> Option<String> {
        self.nodes()
            .iter()
            .find(|node| has_state(node, "focused"))
            .and_then(|node| node["key"].as_str().map(Into::into))
    }
}

fn has_state(node: &Value, state: &str) -> bool {
    node["states"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|value| value.as_str() == Some(state))
}

fn primary() -> Mods {
    Mods {
        cmd: true,
        ctrl: !cfg!(target_os = "macos"),
        logo: cfg!(target_os = "macos"),
        ..Mods::default()
    }
}

#[test]
fn the_board_is_a_nine_by_nine_grid() {
    let window = Window::open();
    let board = window.node("board");
    assert_eq!(board["role"].as_str(), Some("grid"));
    assert_eq!(board["name"].as_str(), Some("Sudoku board"));
    assert_eq!(board["rowCount"].as_u64(), Some(9));
    assert_eq!(board["columnCount"].as_u64(), Some(9));

    let rows = board["children"].as_array().unwrap();
    assert_eq!(rows.len(), 9);
    for (row_index, row) in rows.iter().enumerate() {
        assert_eq!(row["role"].as_str(), Some("row"));
        let name = format!("Row {}", row_index + 1);
        assert_eq!(row["name"].as_str(), Some(name.as_str()));
        let cells = row["children"].as_array().unwrap();
        assert_eq!(cells.len(), 9);
        for (column_index, cell) in cells.iter().enumerate() {
            assert_eq!(cell["role"].as_str(), Some("grid-cell"));
            assert_eq!(cell["rowIndex"].as_u64(), Some(row_index as u64 + 1));
            assert_eq!(cell["columnIndex"].as_u64(), Some(column_index as u64 + 1));
            assert!(
                cell["children"]
                    .as_array()
                    .is_none_or(|parts| parts.is_empty())
            );
        }
    }
}

#[test]
fn cells_say_their_place_value_origin_notes_and_mistake() {
    let mut window = Window::open();
    assert_eq!(window.name("cell-0"), "Row 1, column 1, 5, given");
    assert!(has_state(&window.node("cell-0"), "read-only"));
    assert_eq!(window.name("cell-2"), "Row 1, column 3, empty");

    window.type_text("n");
    window.type_text("4");
    window.type_text("1");
    assert_eq!(window.name("cell-2"), "Row 1, column 3, empty, notes 1 4");

    window.type_text("n");
    window.type_text("4");
    assert_eq!(window.name("cell-2"), "Row 1, column 3, 4, entered");

    window.type_text("1");
    assert_eq!(
        window.name("cell-2"),
        "Row 1, column 3, 1, entered, incorrect"
    );
    assert!(has_state(&window.node("cell-2"), "invalid"));
}

#[test]
fn the_audit_finds_nothing() {
    let mut window = Window::open();
    assert!(
        window.0.a11y_audit().is_empty(),
        "{:?}",
        window.0.a11y_audit()
    );
    window.type_text("1");
    assert!(
        window.0.a11y_audit().is_empty(),
        "{:?}",
        window.0.a11y_audit()
    );
}

#[test]
fn arrows_move_focus_and_selection_together() {
    let mut window = Window::open();
    assert_eq!(window.focused().as_deref(), Some("cell-2"));
    window.key(Key::Right);
    window.key(Key::Down);
    assert_eq!(window.focused().as_deref(), Some("cell-12"));
    assert!(has_state(&window.node("cell-12"), "selected"));
    assert!(!has_state(&window.node("cell-2"), "selected"));
}

#[test]
fn changes_are_announced() {
    let mut window = Window::open();
    window.type_text("1");
    assert_eq!(window.spoken(), ["1 entered. Incorrect number."]);
    window.type_text("n");
    assert_eq!(window.spoken(), ["Pencil notes on."]);
    window.chord(Key::Command('z'), primary());
    assert_eq!(window.spoken(), ["Move undone. Row 1, column 3, empty."]);
}

#[test]
fn modified_keys_leave_the_board_alone() {
    let mut window = Window::open();
    window.chord(Key::Command('4'), primary());
    window.chord(
        Key::Text("4".into()),
        Mods {
            alt: true,
            ..Mods::default()
        },
    );
    window.chord(Key::Right, primary());
    assert_eq!(window.name("cell-2"), "Row 1, column 3, empty");
    assert_eq!(window.focused().as_deref(), Some("cell-2"));
    assert!(window.spoken().is_empty());
}

#[test]
fn the_mouse_plays_and_leaves_the_keyboard_on_the_board() {
    let mut window = Window::open();
    window.click("cell-12");
    assert!(has_state(&window.node("cell-12"), "selected"));
    window.click("digit-1");
    assert_eq!(window.name("cell-12"), "Row 2, column 4, 1, given");
    window.click("cell-10");
    window.click("digit-7");
    assert_eq!(window.name("cell-10"), "Row 2, column 2, 7, entered");
    assert_eq!(window.focused().as_deref(), Some("cell-10"));
    window.click("undo");
    assert_eq!(window.name("cell-10"), "Row 2, column 2, empty");
    window.type_text("2");
    assert_eq!(window.name("mistakes"), "Mistakes 1");
    window.key(Key::Left);
    assert_eq!(window.focused().as_deref(), Some("cell-9"));
}

#[test]
fn assistive_technology_can_select_a_cell() {
    let mut window = Window::open();
    assert!(
        window
            .0
            .accessibility_action("cell-20", Action::Focus, None)
    );
    window.settle();
    assert_eq!(window.focused().as_deref(), Some("cell-20"));
    assert!(has_state(&window.node("cell-20"), "selected"));
    assert!(
        window
            .0
            .accessibility_action("cell-30", Action::Click, None)
    );
    window.settle();
    assert!(has_state(&window.node("cell-30"), "selected"));
}

#[test]
fn tab_visits_the_board_once() {
    let mut window = Window::open();
    window.key(Key::Tab);
    assert_eq!(window.focused().as_deref(), Some("digit-1"));
}

#[test]
fn a_pasted_image_is_previewed_and_announced() {
    let mut window = Window::open();
    let image = ClipboardImage::from_rgba(2, 1, &[255, 0, 0, 255, 0, 0, 255, 255]).unwrap();
    window
        .0
        .paste_content(ClipboardContent::default().with_image(image));
    let expected = "Image opened, 2 by 1 pixels.";
    for _ in 0..200 {
        window.settle();
        if window.spoken().iter().any(|text| text == expected) {
            assert!(
                window
                    .nodes()
                    .iter()
                    .any(|node| node["name"].as_str() == Some("Puzzle photo, 2 by 1 pixels"))
            );
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("the image never opened");
}

#[test]
fn pasting_text_says_there_is_no_image() {
    let mut window = Window::open();
    window.0.paste("hello");
    window.settle();
    assert_eq!(window.spoken(), ["There is no image to paste."]);
}
