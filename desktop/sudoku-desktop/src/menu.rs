//! The native menus. Linux shows them only where the desktop has a global menu, so everything
//! here also has a shortcut in `keys` or a control in the window.

use rune::{App, MenuItem, Tx};

use crate::{
    keys::Command,
    state::{APP_NAME, Dialog, State},
};

pub fn add(app: App<State>) -> App<State> {
    let app = app
        .app_menu_title(APP_NAME)
        .menu_item(MenuItem::about(format!("About {APP_NAME}"), |state, tx| {
            state.show_dialog(Dialog::About, tx);
        }))
        .menu_item(item("Preferences…", Command::Preferences, |state, tx| {
            state.run(Command::Preferences, tx)
        }))
        .menu_item(
            item("New Puzzle", Command::NewPuzzle, |state, tx| {
                state.run(Command::NewPuzzle, tx);
            })
            .menu("File"),
        )
        .menu_item(
            item("Open Photo…", Command::OpenPhoto, |state, tx| {
                state.run(Command::OpenPhoto, tx);
            })
            .menu("File"),
        )
        .menu_item(MenuItem::new("Open Link…", State::ask_for_link).menu("File"))
        .menu_item(MenuItem::new("Rename Puzzle…", State::ask_name).menu("File"))
        .menu_item(MenuItem::new("Copy Puzzle Link", State::share).menu("File"))
        .menu_item(MenuItem::new("Remove Puzzle…", State::ask_to_remove).menu("File"))
        .menu_item(MenuItem::new("Back Up Puzzles…", State::choose_backup_place).menu("File"))
        .menu_item(MenuItem::new("Restore from Backup…", State::choose_backup).menu("File"))
        .menu_item(
            item("Back", Command::Back, |state, tx| {
                state.run(Command::Back, tx);
            })
            .menu("View"),
        )
        .menu_item(
            item("My Puzzles", Command::ShowLibrary, |state, tx| {
                state.run(Command::ShowLibrary, tx);
            })
            .menu("View"),
        )
        .menu_item(
            item("Move History", Command::MoveHistory, |state, tx| {
                state.run(Command::MoveHistory, tx);
            })
            .menu("View"),
        )
        .menu_item(MenuItem::new("Pencil Notes", State::toggle_notes).menu("View"))
        .menu_item(MenuItem::new("Mistake Check", State::toggle_check).menu("View"));
    if cfg!(target_os = "macos") {
        // Brings Undo, Paste, Minimize and Close, which reach the window as keys do. Quit is
        // already in the application menu.
        return app.standard_menus();
    }
    app.menu_item(
        item("Close", Command::Close, |state, tx| {
            state.run(Command::Close, tx);
        })
        .menu("File"),
    )
    .menu_item(
        item("Quit", Command::Quit, |state, tx| {
            state.run(Command::Quit, tx);
        })
        .menu("File"),
    )
    .menu_item(
        item("Undo Move", Command::Undo, |state, tx| {
            state.run(Command::Undo, tx);
        })
        .menu("Edit"),
    )
    .menu_item(MenuItem::new("Paste Image", State::paste_photo).menu("Edit"))
}

fn item(title: &str, command: Command, action: fn(&mut State, &mut Tx)) -> MenuItem<State> {
    let item = MenuItem::new(title, action);
    match format!("mod+{}", command.key()).parse() {
        Ok(shortcut) => item.key_equivalent(shortcut),
        Err(_) => item,
    }
}
