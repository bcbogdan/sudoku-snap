use rune::{ColorScheme, Tx, WindowPlacement};
use serde::{Deserialize, Serialize};
use sudoku_store::{Result, Store};

use super::{State, announce_error};

const THEME: &str = "theme";
const MISTAKE_CHECK: &str = "mistake-check";
const WINDOW: &str = "window";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            Self::System => system_dark,
            Self::Light => false,
            Self::Dark => true,
        }
    }

    /// For the parts of the window the system draws.
    pub fn color_scheme(self) -> ColorScheme {
        match self {
            Self::System => ColorScheme::System,
            Self::Light => ColorScheme::Light,
            Self::Dark => ColorScheme::Dark,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Preferences {
    pub theme: Theme,
    pub mistake_check: bool,
    pub placement: Option<WindowPlacement>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            mistake_check: true,
            placement: None,
        }
    }
}

/// The parts of a window's place worth keeping.
#[derive(Serialize, Deserialize)]
struct SavedWindow {
    position: (i32, i32),
    size: (u32, u32),
    scale: f64,
    maximized: bool,
    full_screen: bool,
}

impl Preferences {
    /// A setting that is missing or cannot be read gets its default.
    pub fn load(store: &Store) -> Self {
        let setting = |name| store.setting(name).ok().flatten();
        let theme = setting(THEME);
        let named = |theme: &Theme, name: &String| theme.label() == name;
        let window = setting(WINDOW)
            .and_then(|window| serde_json::from_str::<SavedWindow>(&window).ok())
            .filter(|window| window.scale.is_finite() && window.scale > 0.0);
        Self {
            theme: Theme::ALL
                .into_iter()
                .find(|choice| theme.as_ref().is_some_and(|name| named(choice, name)))
                .unwrap_or_default(),
            mistake_check: setting(MISTAKE_CHECK).is_none_or(|on| on != "off"),
            placement: window.map(|window| WindowPlacement {
                position: window.position,
                content_size: window.size,
                scale: window.scale,
                maximized: window.maximized,
                full_screen: window.full_screen,
                ..WindowPlacement::default()
            }),
        }
    }
}

pub fn save_placement(store: &Store, placement: &WindowPlacement) -> Result<()> {
    if placement.minimized {
        return Ok(());
    }
    let (position, size) = placement
        .restore
        .unwrap_or((placement.position, placement.content_size));
    let window = SavedWindow {
        position,
        size,
        scale: placement.scale,
        maximized: placement.maximized,
        full_screen: placement.full_screen,
    };
    let window = serde_json::to_string(&window).map_err(std::io::Error::from)?;
    store.save_setting(WINDOW, &window)
}

impl State {
    pub(crate) fn set_theme(&mut self, theme: Theme, tx: &mut Tx) {
        self.preferences.theme = theme;
        tx.set_color_scheme(theme.color_scheme());
        self.save_setting(THEME, theme.label(), tx);
    }

    pub(crate) fn set_mistake_check(&mut self, on: bool, tx: &mut Tx) {
        self.preferences.mistake_check = on;
        self.save_setting(MISTAKE_CHECK, if on { "on" } else { "off" }, tx);
    }

    /// Saves what changed while a restore had the database.
    pub(super) fn save_delayed_settings(&mut self, tx: &mut Tx) {
        if std::mem::take(&mut self.settings_delayed) {
            self.set_theme(self.preferences.theme, tx);
            self.set_mistake_check(self.preferences.mistake_check, tx);
        }
    }

    fn save_setting(&mut self, name: &str, value: &str, tx: &mut Tx) {
        if self.is_restoring() {
            self.settings_delayed = true;
            return;
        }
        if let Some(store) = &self.store
            && let Err(error) = store.save_setting(name, value)
        {
            announce_error(&format!("This setting was not saved. {error}"), tx);
        }
    }
}
