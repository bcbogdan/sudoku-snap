use std::path::PathBuf;

use rune::{App, AppSpec, Waker};

use crate::{
    menu,
    state::{APP_NAME, State, scenes::SCENES},
    theme, view,
};

/// The bundle, the window manager and the desktop file must agree on this.
const APP_ID: &str = "app.sudokusnap.desktop";
/// Wide enough for the board to use the full height.
const SIZE: (f32, f32) = (1_072.0, 760.0);
pub const MIN_SIZE: (f32, f32) = (820.0, 640.0);

/// The whole app, with everything it saves in the given file.
pub fn app(database: Option<PathBuf>) -> App<State> {
    let state = State::open(database);
    let preferences = state.preferences.clone();
    let spec = AppSpec {
        min_size: Some(MIN_SIZE),
        fonts: theme::FONTS,
        families: theme::FAMILIES,
        setup: Some(|state: &mut State, waker: Waker| state.set_waker(waker)),
        poll: Some(State::poll),
        on_key: Some(State::on_key),
        scenes: SCENES,
        ..AppSpec::without_init(APP_NAME, SIZE, view::root)
    };
    let app = spec
        .with_state(state)
        .app_id(APP_ID)
        .color_scheme(preferences.theme.color_scheme())
        .on_focus(State::on_focus)
        .on_power(State::on_power)
        .on_placement(State::on_placement)
        .on_quit(State::on_quit);
    let app = menu::add(app);
    match preferences.placement {
        Some(placement) => app.window_placement(placement),
        None => app.centered(),
    }
}
