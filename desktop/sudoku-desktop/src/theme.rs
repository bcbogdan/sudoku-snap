//! The web app's colours and type, from `app/styles/themes.css` and `tokens.css`.

use rune::{Color, TextStyle};

pub const FONTS: &[&[u8]] = &[
    include_bytes!("../../../public/fonts/bricolage-grotesque-latin-wght.woff2"),
    include_bytes!("../../../public/fonts/jetbrains-mono-latin-wght.woff2"),
];
/// The names inside the files. Google's Bricolage subset is named after its default instance;
/// with any other name, spaces and digits silently come from a fallback font.
pub const FAMILIES: (&str, &str) = ("Bricolage Grotesque 96pt ExtraBold", "JetBrains Mono");

pub const TITLE: TextStyle = TextStyle::new(24.0, 600.0).lh(28.0);
pub const BODY: TextStyle = TextStyle::new(16.0, 400.0).lh(24.0);
pub const CONTROL: TextStyle = TextStyle::new(16.0, 600.0).lh(24.0);
pub const TIMER: TextStyle = TextStyle::new(28.0, 600.0).lh(34.0).mono();
pub const META: TextStyle = TextStyle::new(13.0, 500.0).lh(18.0).mono();

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub paper: Color,
    pub card: Color,
    pub ink: Color,
    pub ink_2: Color,
    pub line: Color,
    pub peer: Color,
    pub pencil: Color,
    pub pencil_soft: Color,
    pub same_digit: Color,
    pub completed: Color,
    pub completed_soft: Color,
    pub mistake: Color,
    pub mistake_soft: Color,
}

pub fn palette(dark: bool) -> Palette {
    let color = |light, night| Color::srgb(if dark { night } else { light });
    Palette {
        paper: color(0xf3f5f7, 0x101722),
        card: color(0xffffff, 0x192333),
        ink: color(0x0e1a2b, 0xf0f4fa),
        ink_2: color(0x4a576a, 0xb5c2d5),
        line: color(0xd5dbe3, 0x495a70),
        peer: color(0xe9eef5, 0x263449),
        pencil: color(0x2447d6, 0xa6bdff),
        pencil_soft: color(0xdce6ff, 0x293e68),
        same_digit: color(0xc7d7ff, 0x314a7c),
        completed: color(0x08694f, 0x84ddba),
        completed_soft: color(0xd6f2e8, 0x173d34),
        mistake: color(0xa8281a, 0xffb4a5),
        mistake_soft: color(0xfce0da, 0x512c2b),
    }
}
