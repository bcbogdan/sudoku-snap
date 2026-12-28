//! The web app's colours and type, from `app/styles/themes.css` and `tokens.css`.

use rune::{Color, TextStyle};

pub const FONTS: &[&[u8]] = &[
    include_bytes!("../../../public/fonts/bricolage-grotesque-latin-wght.woff2"),
    include_bytes!("../../../public/fonts/jetbrains-mono-latin-wght.woff2"),
];
/// The names inside the files. Google's Bricolage subset is named after its default instance;
/// with any other name, spaces and digits silently come from a fallback font.
pub const FAMILIES: (&str, &str) = ("Bricolage Grotesque 96pt ExtraBold", "JetBrains Mono");

pub const HEADING: TextStyle = TextStyle::new(40.0, 700.0).lh(44.0);
pub const TITLE: TextStyle = TextStyle::new(24.0, 600.0).lh(28.0);
pub const BODY: TextStyle = TextStyle::new(16.0, 400.0).lh(24.0);
pub const CONTROL: TextStyle = TextStyle::new(16.0, 600.0).lh(24.0);
pub const TIMER: TextStyle = TextStyle::new(28.0, 600.0).lh(34.0).mono();
pub const BRAND: TextStyle = TextStyle::new(20.0, 700.0).lh(24.0);
pub const SMALL: TextStyle = TextStyle::new(14.0, 400.0).lh(20.0);
pub const META: TextStyle = TextStyle::new(13.0, 500.0).lh(18.0).mono();

/// Yellow is light in both themes, so what is written on it is dark in both.
pub fn on_flash() -> Color {
    Color::srgb(0x0e1a2b)
}

/// A yellow button under the mouse and pressed, mixed as in `app/components/Button.css`.
pub fn flash_hover() -> Color {
    Color::srgb(0xeec73a)
}

pub fn flash_pressed() -> Color {
    Color::srgb(0xe2be39)
}

/// A quarter of the error colour in the dark text, mixed as CSS mixes sRGB.
pub fn error_on_flash(palette: &Palette) -> Color {
    let dark = palette.mistake == Color::srgb(0xffb4a5);
    Color::srgb(if dark { 0x4a414a } else { 0x351e27 })
}

/// Dims the window behind a dialog.
pub fn scrim() -> Color {
    Color::srgb(0x000000).alpha(0.45)
}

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
    pub flash: Color,
    pub flash_soft: Color,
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
        flash: color(0xffd43b, 0xffd43b),
        flash_soft: color(0xfff3bf, 0x493d1b),
        completed: color(0x08694f, 0x84ddba),
        completed_soft: color(0xd6f2e8, 0x173d34),
        mistake: color(0xa8281a, 0xffb4a5),
        mistake_soft: color(0xfce0da, 0x512c2b),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    const THEMES: &str = include_str!("../../../app/styles/themes.css");
    const TOKENS: &str = include_str!("../../../app/styles/tokens.css");

    /// The declarations of the first rule with this selector.
    fn rule(css: &'static str, selector: &str) -> HashMap<&'static str, &'static str> {
        let start = css.find(selector).expect(selector) + selector.len();
        let body = &css[start..start + css[start..].find('}').unwrap()];
        body.split(';')
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.trim(), value.trim()))
            .collect()
    }

    fn seeds(palette: &Palette) -> [(&'static str, Color); 15] {
        // Taken apart by name, so a new colour cannot be left out of the check.
        let Palette {
            paper,
            card,
            ink,
            ink_2,
            line,
            peer,
            pencil,
            pencil_soft,
            same_digit,
            flash,
            flash_soft,
            completed,
            completed_soft,
            mistake,
            mistake_soft,
        } = *palette;
        [
            ("paper", paper),
            ("card", card),
            ("ink", ink),
            ("ink-2", ink_2),
            ("line", line),
            ("peer", peer),
            ("pencil", pencil),
            ("pencil-soft", pencil_soft),
            ("same-digit", same_digit),
            ("flash", flash),
            ("flash-soft", flash_soft),
            ("completed", completed),
            ("completed-soft", completed_soft),
            ("mistake", mistake),
            ("mistake-soft", mistake_soft),
        ]
    }

    fn color(hex: &str) -> Color {
        Color::srgb(u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap())
    }

    #[test]
    fn colours_match_the_web_app() {
        for (dark, selector) in [
            (false, ":root[data-theme='light'] {"),
            (true, ":root[data-theme='dark'] {"),
        ] {
            let web = rule(THEMES, selector);
            let seeds = seeds(&palette(dark));
            for (name, ours) in seeds {
                let theirs = web[format!("--palette-{name}").as_str()];
                assert_eq!(ours, color(theirs), "{name}, dark: {dark}");
            }
            let names = web.keys().filter(|name| name.contains("--palette-"));
            assert_eq!(names.count(), seeds.len());
        }
        let shared = rule(THEMES, "in both supplied themes. */");
        assert_eq!(on_flash(), color(shared["--color-button-flash-text"]));
    }

    #[test]
    fn type_matches_the_web_app() {
        let web = rule(TOKENS, ":root {");
        for (name, style) in [
            ("heading", HEADING),
            ("title", TITLE),
            ("body", BODY),
            ("timer", TIMER),
            ("meta", META),
        ] {
            let expected = format!("{} {}px ", style.weight, style.size);
            let theirs = web[format!("--text-{name}").as_str()];
            assert!(theirs.starts_with(&expected), "{name}: {theirs}");
        }
    }
}
