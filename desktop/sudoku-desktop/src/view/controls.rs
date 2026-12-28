//! Buttons, badges and messages shared by the screens.

use rune::{Color, El, Icon, LiveRegion, TextStyle, Tx, el, icon, row, text};

use super::icons;
use crate::{
    state::State,
    theme::{self, Palette},
};

pub const GAP: f32 = 8.0;
pub const CONTROL_HEIGHT: f32 = 52.0;
pub const SMALL_CONTROL_HEIGHT: f32 = 44.0;
const RADIUS: f32 = 14.0;
const ICON_SIZE: f32 = 20.0;
const SMALL_ICON_SIZE: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Outline,
    Ink,
    Flash,
    Quiet,
}

/// A button. `parts` are drawn in the button's own colour.
pub struct Button<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub icon: Option<&'static Icon>,
    pub icon_last: bool,
    pub look: Look,
    pub enabled: bool,
}

impl<'a> Button<'a> {
    pub fn new(key: &'a str, label: &'a str) -> Self {
        Self {
            key,
            label,
            icon: None,
            icon_last: false,
            look: Look::Outline,
            enabled: true,
        }
    }

    pub fn icon(self, icon: &'static Icon) -> Self {
        Self {
            icon: Some(icon),
            ..self
        }
    }

    pub fn then_icon(self, icon: &'static Icon) -> Self {
        Self {
            icon: Some(icon),
            icon_last: true,
            ..self
        }
    }

    pub fn look(self, look: Look) -> Self {
        Self { look, ..self }
    }

    pub fn enabled(self, enabled: bool) -> Self {
        Self { enabled, ..self }
    }

    pub fn build(self, colors: &Palette) -> El {
        let color = match (self.enabled, self.look) {
            (false, _) | (_, Look::Quiet) => colors.ink_2,
            (_, Look::Ink) => colors.card,
            (_, Look::Flash) => theme::on_flash(),
            (_, Look::Outline) => colors.ink,
        };
        let label = text(self.label).font(theme::CONTROL).color(color);
        let picture = self.icon.map(|it| icon(it, ICON_SIZE).color(color));
        let base = surface(self.key.to_owned(), self.look, self.enabled, colors)
            .label(self.label)
            .h(CONTROL_HEIGHT)
            .px(if self.look == Look::Quiet { 8.0 } else { 20.0 })
            .gap(GAP);
        if self.icon_last {
            base.child(label).children(picture)
        } else {
            base.children(picture).child(label)
        }
    }
}

/// A pressable box without content.
pub fn surface(key: String, look: Look, enabled: bool, colors: &Palette) -> El {
    let base = row()
        .key(key)
        .role("button")
        .focusable(true)
        .center()
        .radius(RADIUS)
        .disabled(!enabled);
    if !enabled {
        return match look {
            Look::Quiet => base,
            _ => base.fill(colors.paper).border(1.0, colors.line),
        };
    }
    match look {
        Look::Ink => base
            .fill(colors.ink)
            .border(1.0, colors.ink)
            .hover_fill(colors.ink_2)
            .press_fill(colors.ink_2),
        Look::Flash => base
            .fill(colors.flash)
            .border(1.0, colors.flash)
            .hover_fill(theme::flash_hover())
            .press_fill(theme::flash_pressed()),
        Look::Outline => base
            .fill(colors.card)
            .border(1.0, colors.ink)
            .hover_fill(colors.peer)
            .press_fill(colors.pencil_soft),
        Look::Quiet => base.hover_fill(colors.peer).press_fill(colors.pencil_soft),
    }
}

/// A mouse click on a control clears focus, so hand the keyboard back to the board. A control
/// pressed from the keyboard keeps its focus.
pub fn press(
    action: impl Fn(&mut State, &mut Tx) + 'static,
) -> impl Fn(&mut State, &mut Tx) + 'static {
    move |state, tx| {
        action(state, tx);
        if tx.focused().is_none() {
            state.focus_board(false, tx);
        }
    }
}

pub fn toggle(key: &str, label: &str, on: bool, enabled: bool, colors: &Palette) -> El {
    let look = if on { Look::Ink } else { Look::Outline };
    let color = match (enabled, on) {
        (false, _) => colors.ink_2,
        (_, true) => colors.card,
        (_, false) => colors.ink,
    };
    let state = text(if on { "On" } else { "Off" })
        .a11y_hidden()
        .font(theme::META)
        .color(color);
    surface(key.into(), look, enabled, colors)
        .role("switch")
        .label(label)
        .checked(on)
        .h(CONTROL_HEIGHT)
        .px(12.0)
        .gap(GAP)
        .child(text(label).font(theme::CONTROL).color(color))
        .child(state)
}

/// One of a few choices, as a pill.
pub fn choice(key: String, label: &str, chosen: bool, enabled: bool, colors: &Palette) -> El {
    let (fill, color) = match (enabled, chosen) {
        (true, true) => (colors.ink, colors.card),
        (true, false) => (colors.card, colors.ink),
        (false, _) => (colors.paper, colors.ink_2),
    };
    let base = row()
        .key(key)
        .label(label)
        .focusable(true)
        .center()
        .h(SMALL_CONTROL_HEIGHT)
        .px(16.0)
        .gap(GAP)
        .radius(20.0)
        .fill(fill)
        .border(1.0, if chosen { colors.ink } else { colors.line })
        .disabled(!enabled)
        .child(text(label).font(theme::CONTROL).color(color));
    if enabled && !chosen {
        base.hover_fill(colors.peer).press_fill(colors.pencil_soft)
    } else {
        base
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeKind {
    InProgress,
    Neutral,
    Completed,
    Draft,
    Replaying,
}

pub fn badge(kind: BadgeKind, label: &str, colors: &Palette) -> El {
    let (picture, fill, color) = match kind {
        BadgeKind::InProgress => (&icons::HALF_DISC, colors.pencil_soft, colors.pencil),
        BadgeKind::Neutral => (&icons::CIRCLE, colors.peer, colors.ink_2),
        BadgeKind::Completed => (&icons::CHECK, colors.completed_soft, colors.completed),
        BadgeKind::Draft => (&icons::PENCIL, colors.flash_soft, colors.ink),
        BadgeKind::Replaying => (&icons::HISTORY, colors.flash, theme::on_flash()),
    };
    row()
        .items_center()
        .gap(GAP)
        .px(8.0)
        .py(4.0)
        .radius(8.0)
        .fill(fill)
        .child(icon(picture, SMALL_ICON_SIZE).color(color))
        .child(text(label).font(theme::META).color(color))
}

/// An error. The state announces it, so the element itself stays quiet.
pub fn alert(key: &str, message: &str, width: f32, colors: &Palette) -> El {
    const PADDING: f32 = 12.0;
    let room = width - 2.0 * PADDING - ICON_SIZE - PADDING;
    row()
        .key(key)
        .role("alert")
        .live_region(LiveRegion::Off)
        .w(width)
        .items_start()
        .gap(PADDING)
        .padding(PADDING)
        .radius(RADIUS)
        .fill(colors.mistake_soft)
        .child(icon(&icons::ALERT, ICON_SIZE).color(colors.mistake))
        .child(
            text(message)
                .font(theme::CONTROL)
                .color(colors.mistake)
                .w(room)
                .wrap(),
        )
}

/// A bar filled up to `share`, from 0 to 1. What it means is up to the caller to say.
pub fn progress(share: f64, width: f32, color: Color, colors: &Palette) -> El {
    const HEIGHT: f32 = 8.0;
    el().size(width, HEIGHT)
        .radius(HEIGHT / 2.0)
        .fill(colors.line)
        .child(
            el().absolute(0.0, 0.0)
                .size(width * share as f32, HEIGHT)
                .radius(HEIGHT / 2.0)
                .fill(color),
        )
}

pub fn heading(key: &str, title: &str, level: u32, style: TextStyle, colors: &Palette) -> El {
    text(title)
        .key(key)
        .role("heading")
        .level(level)
        .font(style)
        .color(colors.ink)
}

pub fn body(message: &str, colors: &Palette) -> El {
    text(message).font(theme::BODY).color(colors.ink_2).wrap()
}

pub fn card(colors: &Palette) -> El {
    rune::col()
        .radius(20.0)
        .fill(colors.card)
        .border(1.0, colors.line)
        .padding(16.0)
}
