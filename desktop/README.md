# Sudoku desktop trial

A small window on [Rune](https://github.com/anomalyco/rune) that plays one built-in puzzle with
`sudoku-core`. It exists to decide whether Rune passes the phase 5 gate in
[the multiplatform plan](../docs/multiplatform-plan.md). Progress is kept in memory only.

This is its own Cargo workspace, with its own toolchain and lockfile, so Rune never reaches the
root workspace or the web build. `src/game` has no UI types; `AttemptStore` in `src/game/store.rs`
is where SQLite goes later, and `DecodedImage` in `src/photo.rs` is what a scanner receives.

## Run

```sh
cd desktop
cargo run
```

Linux needs `libxkbcommon0`, plus `libxkbcommon-x11-0` for X11. Opening a file needs a desktop
portal, such as `xdg-desktop-portal-gtk`. macOS needs the Xcode command line tools.

| Key                    | Action                |
| ---------------------- | --------------------- |
| Arrows                 | Move                  |
| 1 to 9                 | Enter a digit or note |
| 0, Backspace, Delete   | Erase                 |
| N                      | Turn notes on or off  |
| Ctrl+Z, Ctrl+O, Ctrl+V | Undo, open, paste     |

On a Mac, use Command instead of Ctrl.

## Check

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
RENDER_DIR=/tmp/sudoku-renders cargo test --locked
```

The tests render the board offscreen in light and dark. `RENDER_DIR` keeps the images. Without a
GPU, Linux needs `mesa-vulkan-drivers`.

## Bundle

Install the CLI from the commit pinned in `Cargo.toml`:

```sh
cargo install --locked --git https://github.com/anomalyco/rune --rev <commit> rune-cli
rune bundle -p sudoku-desktop
```
