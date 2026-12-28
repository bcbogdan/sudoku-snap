//! Renders the app offscreen in both themes. Set `RENDER_DIR` to keep the images.

use std::{env, fs, path::PathBuf};

use rune::tooling::{HeadlessStepperConfig, RgbaFrame};
use sudoku_desktop::app;

const SIZE: (f32, f32) = (980.0, 720.0);
const PAPER_LIGHT: [u8; 4] = [0xf3, 0xf5, 0xf7, 0xff];
const PAPER_DARK: [u8; 4] = [0x10, 0x17, 0x22, 0xff];
const SELECTED_LIGHT: [u8; 4] = [0xdc, 0xe6, 0xff, 0xff];
const SELECTED_DARK: [u8; 4] = [0x29, 0x3e, 0x68, 0xff];
const COMPLETED_LIGHT: [u8; 4] = [0xd6, 0xf2, 0xe8, 0xff];

fn render(scene: &str, dark: bool) -> RgbaFrame {
    let config = HeadlessStepperConfig::default()
        .size(SIZE.0, SIZE.1)
        .dark(dark)
        .scene(scene)
        .settle_passes(4);
    let mut stepper = app().headless_stepper(config).unwrap();
    stepper.step_frames(2).unwrap();
    let frame = stepper.read_rgba_buffer().unwrap();
    if let Some(folder) = env::var_os("RENDER_DIR").map(PathBuf::from) {
        let theme = if dark { "dark" } else { "light" };
        let pixels = frame.bytes.to_vec();
        let png = rune::to_png(frame.width, frame.height, pixels);
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join(format!("{scene}-{theme}.png")),
            rune::task::block_on(png).unwrap(),
        )
        .unwrap();
    }
    frame
}

fn count(frame: &RgbaFrame, color: [u8; 4]) -> usize {
    frame
        .bytes
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| **pixel == color)
        .count()
}

#[test]
fn light_and_dark_use_the_web_palette() {
    for (dark, paper, selected) in [
        (false, PAPER_LIGHT, SELECTED_LIGHT),
        (true, PAPER_DARK, SELECTED_DARK),
    ] {
        let frame = render("playing", dark);
        assert_eq!((frame.width, frame.height), (980, 720));
        assert_eq!(frame.pixel(2, 2), Some(paper));
        assert!(count(&frame, selected) > 1_000, "dark: {dark}");
    }
}

#[test]
fn a_solved_board_turns_green() {
    assert!(count(&render("solved", false), COMPLETED_LIGHT) > 10_000);
    render("solved", true);
}
