//! What each key press means.

use rune::{Key, KeyEvent, Mods};
use sudoku_core::board::Digit;

use crate::cell::Direction;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    Move(Direction),
    Digit(Digit),
    Erase,
    ToggleNotes,
    App(Command),
}

/// What the menus and the keyboard can both ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    NewPuzzle,
    OpenPhoto,
    ShowLibrary,
    Back,
    MoveHistory,
    Undo,
    Preferences,
    Close,
    Quit,
}

const COMMANDS: [(char, Command); 9] = [
    ('n', Command::NewPuzzle),
    ('o', Command::OpenPhoto),
    ('l', Command::ShowLibrary),
    ('[', Command::Back),
    ('y', Command::MoveHistory),
    ('z', Command::Undo),
    (',', Command::Preferences),
    ('w', Command::Close),
    ('q', Command::Quit),
];

impl Command {
    /// The key that goes with Command on a Mac and Control elsewhere.
    pub fn key(self) -> char {
        COMMANDS
            .into_iter()
            .find(|(_, command)| *command == self)
            .map_or(' ', |(key, _)| key)
    }
}

pub fn shortcut(event: &KeyEvent) -> Option<Shortcut> {
    if only_primary(event.mods) {
        return COMMANDS
            .into_iter()
            .find(|(key, _)| event.is_command(*key))
            .map(|(_, command)| Shortcut::App(command));
    }
    let Mods {
        shift,
        cmd,
        alt,
        ctrl,
        logo,
    } = event.mods;
    if cmd || alt || ctrl || logo {
        return None;
    }
    if let Key::Text(text) = &event.key {
        // Shift is allowed here because some layouts need it to type a digit.
        return typed(text, shift);
    }
    if shift {
        return None;
    }
    match event.key {
        Key::Up => Some(Shortcut::Move(Direction::Up)),
        Key::Down => Some(Shortcut::Move(Direction::Down)),
        Key::Left => Some(Shortcut::Move(Direction::Left)),
        Key::Right => Some(Shortcut::Move(Direction::Right)),
        Key::Backspace | Key::Delete => Some(Shortcut::Erase),
        _ => None,
    }
}

fn typed(text: &str, shift: bool) -> Option<Shortcut> {
    match text {
        "0" => Some(Shortcut::Erase),
        // Caps Lock types a capital without Shift.
        "n" | "N" if !shift => Some(Shortcut::ToggleNotes),
        _ => {
            let value = text.parse().ok().filter(|_| text.len() == 1)?;
            Digit::new(value).ok().map(Shortcut::Digit)
        }
    }
}

/// Command alone on a Mac, Control alone elsewhere, where Rune also reports `cmd`.
fn only_primary(mods: Mods) -> bool {
    let other = if cfg!(target_os = "macos") {
        mods.ctrl
    } else {
        mods.logo
    };
    mods.cmd && !mods.shift && !mods.alt && !other
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, mods: Mods) -> Option<Shortcut> {
        shortcut(&KeyEvent { key, mods })
    }

    fn text(value: &str) -> Key {
        Key::Text(value.into())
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
    fn plain_keys_play() {
        let plain = Mods::default();
        let seven = Digit::new(7).unwrap();
        assert_eq!(press(text("7"), plain), Some(Shortcut::Digit(seven)));
        assert_eq!(press(text("0"), plain), Some(Shortcut::Erase));
        assert_eq!(press(Key::Backspace, plain), Some(Shortcut::Erase));
        assert_eq!(press(Key::Delete, plain), Some(Shortcut::Erase));
        assert_eq!(press(text("N"), plain), Some(Shortcut::ToggleNotes));
        assert_eq!(press(Key::Up, plain), Some(Shortcut::Move(Direction::Up)));
        assert_eq!(press(text("x"), plain), None);
        assert_eq!(press(text("12"), plain), None);
        assert_eq!(press(Key::Tab, plain), None);
    }

    #[test]
    fn modified_keys_do_not_play() {
        let modifiers = [
            primary(),
            Mods {
                alt: true,
                ..Mods::default()
            },
            Mods {
                ctrl: true,
                ..Mods::default()
            },
            Mods {
                logo: true,
                ..Mods::default()
            },
        ];
        for mods in modifiers {
            for key in [text("5"), Key::Command('5'), text("n")] {
                assert_eq!(press(key.clone(), mods), None, "{key:?} with {mods:?}");
            }
            for key in [Key::Left, Key::Backspace, Key::Delete] {
                assert_eq!(press(key.clone(), mods), None, "{key:?} with {mods:?}");
            }
        }
    }

    #[test]
    fn shift_types_digits_but_does_nothing_else() {
        let shift = Mods {
            shift: true,
            ..Mods::default()
        };
        let one = Digit::new(1).unwrap();
        assert_eq!(press(text("1"), shift), Some(Shortcut::Digit(one)));
        assert_eq!(press(text("N"), shift), None);
        assert_eq!(press(Key::Left, shift), None);
        assert_eq!(press(Key::Delete, shift), None);
    }

    #[test]
    fn commands_need_exactly_the_primary_modifier() {
        for (key, command) in COMMANDS {
            let pressed = press(Key::Command(key), primary());
            assert_eq!(pressed, Some(Shortcut::App(command)));
            assert_eq!(command.key(), key);
        }
        let redo = Mods {
            shift: true,
            ..primary()
        };
        let with_alt = Mods {
            alt: true,
            ..primary()
        };
        assert_eq!(press(Key::Command('z'), redo), None);
        assert_eq!(press(Key::Command('z'), with_alt), None);
        assert_eq!(press(text("z"), Mods::default()), None);
    }
}
