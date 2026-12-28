# Sudoku Snap for the desktop

The Sudoku app for macOS and Linux, drawn with [Rune](https://github.com/anomalyco/rune). It
shares its rules and scanner with the web app through `crates/sudoku-core` and
`crates/sudoku-scan`, keeps puzzles in one SQLite file, and never uses the network.

| Crate            | What it holds                                            |
| ---------------- | -------------------------------------------------------- |
| `sudoku-store`   | Saved puzzles. See [its README](sudoku-store/README.md)  |
| `sudoku-desktop` | The app: `state` decides, `view` draws, `game` has no UI |

This is its own Cargo workspace, with its own toolchain and lockfile, so Rune never reaches the
root workspace or the web build.

## Install

Every CI run of the Desktop workflow offers `sudoku-snap-macos-latest` and
`sudoku-snap-ubuntu-latest` at the bottom of its page.

**macOS.** Unzip the app and move it to Applications. It is not signed by a known developer, so
macOS refuses to open it the first time. Open System Settings, then Privacy & Security, scroll to
the message about Sudoku Snap and choose Open Anyway. Or run
`xattr -dr com.apple.quarantine "/Applications/Sudoku Snap.app"`. The build is for Apple silicon.

**Debian and Ubuntu.** `sudo apt install ./sudoku-desktop_*.deb`

**Other Linux.** Unpack the `.tar.gz`. It needs `libxkbcommon`, on X11 also `libxkbcommon-x11`,
and a Vulkan driver. Choosing a photo needs a desktop portal, such as
`xdg-desktop-portal-gtk`; dropping or pasting one does not.

## Keys

| Key                        | Action                         |
| -------------------------- | ------------------------------ |
| Ctrl+N, Ctrl+O             | New puzzle, open a photo       |
| Ctrl+V                     | Paste a photo or a puzzle link |
| Ctrl+L                     | My puzzles                     |
| Ctrl+[                     | Back                           |
| Ctrl+Y                     | Move history, or back to play  |
| Ctrl+Z                     | Undo                           |
| Ctrl+comma, Ctrl+W, Ctrl+Q | Preferences, close, quit       |
| Arrows, 1 to 9             | Move, enter a digit or note    |
| Left, Right, Home, End     | Step through moves in a replay |
| 0, Backspace, Delete       | Erase                          |
| N                          | Turn notes on or off           |

On a Mac, use Command instead of Ctrl.

## Backups

"Back up or restore" in the library writes and reads the same files as the web app, which is how
puzzles move between the two. [The format](../docs/backup-format.md) decides what a restore adds.
[What differs from the web app](../docs/desktop-behaviour.md) is listed separately.

The file does not say how to turn a photo upright, because the web app does not record it. A
restored photo is read again the first time it is opened, and the answer is saved.

## Develop

```sh
cd desktop
SUDOKU_DATA_DIR=/tmp/sudoku-data cargo run
```

Without `SUDOKU_DATA_DIR` this uses your own puzzles. macOS needs the Xcode command line tools.

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
RENDER_DIR=/tmp/sudoku-renders cargo test --locked
```

`tests/ui` drives every screen without a window. `RENDER_DIR` keeps the offscreen renders, for
which Linux without a GPU needs `mesa-vulkan-drivers`. To run the kill test harder than CI does:

```sh
SUDOKU_KILLS=1000 cargo test --release -p sudoku-store --test processes -- --nocapture
SUDOKU_KILLS=400 cargo test --release -p sudoku-store --test backup -- --nocapture killed
```

`cargo run --release --example scan -- photo.jpg` reads photos as the app does and prints the same
JSON as the example in `crates/sudoku-scan`, for comparing the two.

## Package

```sh
cargo install --locked --git https://github.com/anomalyco/rune --rev <commit in Cargo.toml> rune-cli
./bundle.sh /tmp/sudoku-bundle
```

The script adds the Debian dependencies that Rune leaves out.
