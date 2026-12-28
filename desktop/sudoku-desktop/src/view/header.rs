use rune::{El, Tx, icon, row, text};

use super::{
    HEADER_HEIGHT,
    controls::{BadgeKind, Button, GAP, Look, badge, surface},
    icons,
};
use crate::{
    keys::Command,
    state::{APP_NAME, Dialog, Screen, State},
    theme::{self, Palette},
};

static MARK: rune::Icon = rune::Icon {
    name: "mark",
    view: 28.0,
    body: concat!(
        r#"<path d="M9 3H5a2 2 0 00-2 2v4m16-6h4a2 2 0 012 2v4M3 19v4a2 2 0 002 2h4m10 0h4a2 2 0 002-2v-4" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round"/>"#,
        r#"<g fill="currentColor"><circle cx="10" cy="10" r="1.2"/><circle cx="14" cy="10" r="1.2"/><circle cx="18" cy="10" r="1.2"/><circle cx="10" cy="14" r="1.2"/><circle cx="14" cy="14" r="2.3"/><circle cx="18" cy="14" r="1.2"/><circle cx="10" cy="18" r="1.2"/><circle cx="14" cy="18" r="1.2"/><circle cx="18" cy="18" r="1.2"/></g>"#
    ),
};

/// The way back, the name of the puzzle and where it stands, and the preferences.
pub fn header(state: &State, colors: &Palette) -> El {
    let start = match state.screen {
        Screen::Library(_) | Screen::Unavailable(_) => brand(colors),
        _ => {
            let label = match state.screen {
                Screen::Play(_) | Screen::Replay(_) => "All attempts",
                _ => "My puzzles",
            };
            Button::new("back", label)
                .icon(&icons::CHEVRON_LEFT)
                .look(Look::Quiet)
                .build(colors)
                .on_press(|state: &mut State, tx: &mut Tx| state.run(Command::Back, tx))
        }
    };
    let status = match &state.screen {
        Screen::Review(_) => Some((BadgeKind::Draft, "Review clues")),
        Screen::Play(screen) if screen.replay.is_some() => {
            Some((BadgeKind::Replaying, "Viewing history"))
        }
        Screen::Replay(_) => Some((BadgeKind::Replaying, "Viewing history")),
        Screen::Play(screen) if screen.game.completed() => {
            Some((BadgeKind::Completed, "Completed"))
        }
        Screen::Play(_) => Some((BadgeKind::InProgress, "In progress")),
        _ => None,
    };
    let puzzle = state.puzzle();
    // The page of a puzzle shows its title itself, with more room for it.
    let titled = puzzle.filter(|_| status.is_some());
    let title = titled.map(|puzzle| {
        text(puzzle.name.as_str())
            .key("title")
            .role("heading")
            .level(1)
            .font(theme::TITLE)
            .color(colors.ink)
            .max_lines(1)
            .shrink()
    });
    let action = |key, label, name: &str| {
        Button::new(key, label)
            .look(Look::Quiet)
            .build(colors)
            .label(name)
    };
    let share = puzzle.map(|_| action("share", "Share", "Share puzzle").on_press(State::share));
    let remove = matches!(state.screen, Screen::Review(_) | Screen::Details(_))
        .then(|| action("remove", "Remove", "Remove puzzle").on_press(State::ask_to_remove));
    row()
        .key("header")
        .role("banner")
        .h(HEADER_HEIGHT)
        .w_full()
        .gap(GAP)
        .items_center()
        .child(start)
        .child(
            row()
                .key("place")
                .grow(1.0)
                .shrink()
                .gap(12.0)
                .items_center()
                .children(title)
                .children(titled.map(|_| rename_button(colors)))
                .children(status.map(|(kind, label)| badge(kind, label, colors))),
        )
        .children(share)
        .children(remove)
        .child(
            Button::new("preferences", "Preferences")
                .look(Look::Quiet)
                .enabled(!matches!(state.screen, Screen::Unavailable(_)))
                .build(colors)
                .on_press(|state: &mut State, tx: &mut Tx| {
                    state.show_dialog(Dialog::Preferences, tx)
                }),
        )
}

pub fn rename_button(colors: &Palette) -> El {
    icon_button("rename", "Rename puzzle", &icons::PENCIL, true, colors).on_press(State::ask_name)
}

fn brand(colors: &Palette) -> El {
    row()
        .key("brand")
        .items_center()
        .gap(GAP)
        .child(icon(&MARK, 28.0).color(colors.ink))
        .child(text(APP_NAME).font(theme::BRAND).color(colors.ink))
}

/// A square button that shows only an icon.
pub fn icon_button(
    key: &str,
    label: &str,
    picture: &'static rune::Icon,
    enabled: bool,
    colors: &Palette,
) -> El {
    let color = if enabled { colors.ink } else { colors.ink_2 };
    surface(key.into(), Look::Outline, enabled, colors)
        .label(label)
        .size(36.0, 36.0)
        .radius(8.0)
        .child(icon(picture, 16.0).color(color))
}
