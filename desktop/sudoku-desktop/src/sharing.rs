//! Links that hold a whole puzzle. They open in the web app, and this app reads them without
//! contacting it. Has no UI types.

use std::iter;

use sudoku_core::{
    board::Board,
    error::{Error, Result},
    sharing::{SharedPuzzle, decode, encode},
};

const SITE: &str = "https://sudoku.orb1t.dev/";

pub fn link(clues: &Board, name: &str) -> Result<String> {
    Ok(format!("{SITE}?p={}&n={}", encode(clues)?, escaped(name)))
}

/// True for text worth reading as a link, even if it then turns out to be a bad one.
pub fn looks_like_link(text: &str) -> bool {
    query(text).is_some_and(|query| value(query, "p").is_some())
}

/// Takes a link from any address, because the puzzle is in the link and not at the address.
pub fn read_link(text: &str) -> Result<SharedPuzzle> {
    let query = query(text).ok_or(Error::InvalidLink)?;
    let puzzle = value(query, "p").ok_or(Error::InvalidLink)?;
    decode(&puzzle, value(query, "n").as_deref())
}

fn query(text: &str) -> Option<&str> {
    let text = text.trim();
    let scheme = text.split_once("://")?.0;
    let web = scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http");
    if !web || text.contains(char::is_whitespace) {
        return None;
    }
    let (address, _) = text.split_once('#').unwrap_or((text, ""));
    Some(address.split_once('?')?.1)
}

/// The first value with this name, as `URLSearchParams` gives it.
fn value(query: &str, name: &str) -> Option<String> {
    let pairs = query.split('&');
    let mut pairs = pairs.map(|pair| pair.split_once('=').unwrap_or((pair, "")));
    let (_, value) = pairs.find(|(key, _)| unescaped(key) == name)?;
    Some(unescaped(value))
}

/// The encoding of web forms, which `URLSearchParams` writes and reads.
fn escaped(text: &str) -> String {
    let mut result = String::new();
    for byte in text.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                result.push(char::from(byte));
            }
            b' ' => result.push('+'),
            _ => result.push_str(&format!("%{byte:02X}")),
        }
    }
    result
}

fn unescaped(text: &str) -> String {
    let mut rest = text.as_bytes();
    let bytes = iter::from_fn(|| {
        let (&first, after) = rest.split_first()?;
        let digit = |at: usize| char::from(*after.get(at)?).to_digit(16);
        let escaped = (first == b'%').then(|| Some(digit(0)? * 16 + digit(1)?));
        if let Some(Some(byte)) = escaped {
            rest = &after[2..];
            return u8::try_from(byte).ok();
        }
        rest = after;
        Some(if first == b'+' { b' ' } else { first })
    });
    String::from_utf8_lossy(&bytes.collect::<Vec<_>>()).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLUES: &str =
        "530070000600195000098000060800060003400803001700020006060000280000419005000080079";

    #[test]
    fn a_link_comes_back_as_the_same_puzzle() {
        let clues = Board::parse(CLUES).unwrap();
        for name in [
            "Quiet Meadow",
            "50% & more + #1?",
            "Müde Füße 数独 🧩",
            "a=b",
        ] {
            let link = link(&clues, name).unwrap();
            assert!(link.is_ascii() && link.starts_with("https://sudoku.orb1t.dev/?p=1."));
            let shared = read_link(&format!("  {link}\n")).unwrap();
            assert_eq!((shared.name.as_str(), &shared.clues), (name, &clues));
        }
    }

    /// Written by `puzzleShareURL` in `lib/sharing.ts`.
    #[test]
    fn links_are_the_ones_the_web_app_writes() {
        let clues = Board::parse(CLUES).unwrap();
        let web = include_str!("../tests/fixtures/web-links.txt");
        let mut links = web.lines();
        for name in [
            "Quiet Meadow 1A2B",
            "50% & more + #1?",
            "Müde Füße 数独 🧩 ~!*'()",
        ] {
            assert_eq!(link(&clues, name).unwrap(), links.next().unwrap());
        }
    }

    #[test]
    fn other_text_is_no_link() {
        let clues = Board::parse(CLUES).unwrap();
        let good = link(&clues, "A").unwrap();
        for text in [
            "",
            "hello",
            "https://sudoku.orb1t.dev/",
            "https://sudoku.orb1t.dev/?puzzle=1",
            "file:///tmp/a?p=1",
            &format!("see {good}"),
        ] {
            assert!(!looks_like_link(text), "{text}");
            assert_eq!(read_link(text), Err(Error::InvalidLink));
        }
        assert!(looks_like_link("https://sudoku.orb1t.dev/?p=nonsense"));
        for bad in ["?p=nonsense", "?p=", "?p=1.%", "?p=1.%F"] {
            let link = format!("https://sudoku.orb1t.dev/{bad}");
            assert_eq!(read_link(&link), Err(Error::InvalidLink), "{bad}");
        }
        let unnamed = good.split("&n=").next().unwrap();
        assert_eq!(read_link(unnamed).unwrap().name, "Shared puzzle");
        let blank = read_link(&format!("{unnamed}&n=+"));
        assert_eq!(blank, Err(Error::InvalidName));
    }

    #[test]
    fn a_puzzle_that_repeats_a_clue_has_no_link() {
        let clues = Board::parse(&CLUES.replace("53", "55")).unwrap();
        assert_eq!(link(&clues, "A"), Err(Error::ConflictingClues));
    }
}
