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
        _ => Button::new("back", "My puzzles")
            .icon(&icons::CHEVRON_LEFT)
            .look(Look::Quiet)
            .build(colors)
            .on_press(|state: &mut State, tx: &mut Tx| state.run(Command::ShowLibrary, tx)),
    };
    let (name, status) = match &state.screen {
        Screen::Review(screen) => (
            Some(screen.review.name()),
            Some(badge(BadgeKind::Draft, "Review clues", colors)),
        ),
        Screen::Play(screen) if screen.game.completed() => (
            Some(screen.game.name()),
            Some(badge(BadgeKind::Completed, "Completed", colors)),
        ),
        Screen::Play(screen) => (
            Some(screen.game.name()),
            Some(badge(BadgeKind::InProgress, "In progress", colors)),
        ),
        _ => (None, None),
    };
    let title = match name {
        Some(name) => text(name)
            .key("title")
            .role("heading")
            .level(1)
            .font(theme::TITLE)
            .color(colors.ink)
            .max_lines(1)
            .shrink(),
        None => rune::el(),
    };
    row()
        .role("banner")
        .h(HEADER_HEIGHT)
        .w_full()
        .gap(16.0)
        .items_center()
        .child(start)
        .child(
            row()
                .grow(1.0)
                .shrink()
                .gap(12.0)
                .items_center()
                .child(title)
                .children(status),
        )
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

fn brand(colors: &Palette) -> El {
    row()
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
