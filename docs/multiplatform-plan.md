# Multiplatform plan: Rust core, React web app, Rune desktop app

Status: accepted 2026-12-27, phases 0 to 2 implemented; the TypeScript fallback is still to be removed. It supersedes the TypeScript-only
decision in [rust-retirement.md](rust-retirement.md).

## Goal

One Rust implementation of the Sudoku domain, used by two apps:

- **Web:** the existing Next.js/React app, calling the core through Wasm.
- **Desktop:** a new Rune app for macOS and Linux, linking the core directly. Windows
  is deferred.

Out of scope: mobile apps, accounts, sync, and replacing the React UI with Rune's
web target (its own docs call that target experimental).

## Why the first attempt was slow, and what changes

The core was not slow; the web adapter was. For every move it ran
`JSON.stringify([puzzle, attempt])` over the full history to check that its
resident session was still current, then again on commit.

Rebuilt from `4f24d21` and measured in Node 22, median ms per move:

| Moves in history | TypeScript | Old Wasm adapter | Resident session, no full-history check |
| ---------------: | ---------: | ---------------: | --------------------------------------: |
|              200 |       0.06 |             1.94 |                                    0.04 |
|            1,000 |       0.08 |            11.39 |                                    0.05 |
|           10,000 |       0.10 |            87.67 |                                    0.04 |

These exclude storage and UI. Moves are imperceptible in both languages, so the
reason for Rust is one shared implementation, not speed.

Timer saves also changed the adapter's identity string, forcing a full restore:
about 7 ms at 200 moves and 43 ms at 1,000.

**Boundary rules that prevent a repeat:**

1. Nothing proportional to history length crosses the boundary per move.
2. A session is identified by attempt ID plus the `historyId` that schema 3 already
   stores, never by serialized contents.
3. Timing is an input to each command, not part of session identity. A timer save
   must not invalidate a session.
4. The core returns only the new header and at most one appended move.
5. Restore and solve before opening an IndexedDB transaction.

## Architecture

```text
crates/
  sudoku-core/      rules, solver, history, timing, share links, backup format
  sudoku-wasm/      thin browser binding
  sudoku-backup-wasm/ thin browser binding for backups, downloaded only when used
  sudoku-scan/      photo pixels -> 81 cells + confidence (phase 4)
  sudoku-scan-wasm/ thin browser binding for the scanner, downloaded only for photos
desktop/            separate Cargo workspace
  sudoku-store/     SQLite persistence
  sudoku-desktop/   Rune app
app/ lib/ tests/    web app, not moved
```

| Concern                                          | Owner                               |
| ------------------------------------------------ | ----------------------------------- |
| Rules, solver, undo, completion, timing, backups | `sudoku-core`                       |
| Clock, IDs, randomness                           | Each app, passed in as values       |
| Persistence                                      | IndexedDB on web, SQLite on desktop |
| UI, input, accessibility, theming                | React on web, Rune on desktop       |
| Camera, files, clipboard, windows                | Each app                            |

Decisions behind this layout:

- **`desktop/` is its own workspace.** Rune needs Rust 1.99 and locks its own
  `wasm-bindgen` version; the web binding pins an exact one. Separate lockfiles stop
  a Rune bump from changing the web build.
- **The web app stays at the repository root.** Moving it would disturb Vercel
  settings and 754 screenshot baselines without helping the core.
- **Rune types never enter `crates/`.** Rune is pre-release, so replacing it must
  cost only `sudoku-desktop`.
- **The core has no I/O.** Both apps follow prepare, persist, accept, publish.

### Core interface

`Session` from the old core already has the right shape: `prepare(command, context)`
returns a bounded candidate, the app saves it, then calls `accept`. Dropping the
candidate cancels the move. Three changes:

- `CommandContext` carries the current active time, so timer saves stay outside it.
- `solve` takes a search budget and can return `BudgetExceeded`. The core has no
  clock, so the budget counts search nodes, which also makes it deterministic.
- `backup` encodes and decodes a versioned export of puzzles, attempts and moves.

The budget is required, not an optimization. A TypeScript bitmask prototype with hidden-single
pruning needed 3,105 nodes for a well-known hard puzzle, but 18.7 million nodes and
23 seconds for one unsolvable 17-clue board.

### One exception to sharing

Server metadata and the preview image decode share links on the server. Keep that
small TypeScript codec, tested against the same `benchmarks/fixtures/sharing.json`
as Rust. Running Wasm in those routes would add risk for little gain.

## Phases

Each phase ends in a gate. Do not start work that depends on an unmet gate.

```text
0 stabilize -> 1 core -> 2 web on core -> 3 backup ---+
                    \-> 5 Rune trial -----------------+-> 6 desktop app -> 7 release
0 stabilize -> 4 scanner prototype -------------------+
```

### Phase 0: stabilize the web app

Later phases use this app as the reference, so fix known faults first.

- Update Next.js and `sharp` past the published advisories.
- Stop a long-press release from activating the dial (`app/NumberDial.tsx`,
  `app/components/SudokuBoard.tsx`) and add a touch test.
- Isolate damaged attempts instead of failing the library
  (`listAttemptPresentations` in `lib/storage.ts`).
- Reject shapes without a 9×9 grid (`findGridCorners` in
  `lib/sudoku-image-processing.ts`).
- Add CI: typecheck, unit tests, build, browser tests.

**Gate:** CI is green and each fix has a regression test.

Result, 2026-12-27: passed. OCR accuracy is unchanged on the
evaluation set, and four paper-edge images went from about 30 wrong cells each to none.

### Phase 1: restore and harden the core

- Restore `crates/sudoku-core` from `4f24d21`. The TypeScript rules in
  `lib/attempts.ts`, `lib/sudoku.ts`, `lib/sharing.ts` and `lib/focus-clock.ts`
  have not changed since then. Do not restore `sudoku-ffi`.
- Replace the solver with a bitmask search plus the node budget.
- Move timing into the command context, and cap implausible gaps such as sleep.
- Add a differential test: run identical random command sequences through the
  TypeScript and Rust engines and compare every resulting record.

**Gate:** existing fixtures and the differential test pass; the known bad board
returns `BudgetExceeded`; formatting, Clippy and tests run in CI.

Result, 2026-12-27: passed. The engines agreed on 112,903 random
steps across 1,500 games. The known bad board stops after about 0.4 seconds.

### Phase 2: move the web app onto the core

- Restore `sudoku-wasm` with the boundary rules above. Key sessions by attempt ID
  and `historyId`.
- Implement the existing `GameEngine` interface in `lib/game-engine.ts`, so storage
  transactions, revision checks and recovery stay as they are.
- Run solving in the existing worker. The search budget bounds it, so it needs no
  cancellation.
- Build Wasm in CI and commit the output, with a check that it matches the source.
  Vercel then keeps running only `npm ci` and `npm run build`.
- Ship with a build flag that falls back to TypeScript, then delete that engine and the
  flag. Two engines must not become permanent.

**Gate:**

- All unit and browser tests pass on the Rust engine.
- In a production browser build, median and worst-case move time is no worse than
  TypeScript at 50, 200 and 1,000 moves, including after a timer save.
- A test asserts that bytes crossing the boundary per move do not grow with history.
- Added download stays under 150 KB gzipped. The old module was 132 KB unoptimized.

If the performance gate fails, stop and profile before going further.

Result, 2026-12-27: 52 KB gzipped. In Chromium a move takes 0.1 ms or less at the median in
both engines, and saving it takes about 3 ms, nearly all in IndexedDB. One exception to the
worst-case target: the first move after opening an attempt also validates its history, which
takes about 1, 4 and 17 ms at 50, 200 and 1,000 moves. That is not noticeable, so it is
accepted. An attempt that fails validation stays readable but cannot be continued.

### Phase 3: backup and restore

- Define one versioned file containing puzzles, photos, attempts, moves and timers.
- Add export and import to the web app. Import adds missing records and never
  overwrites newer ones silently.
- Request persistent browser storage after the first save.

**Gate:** export, clear, import reproduces every record exactly; damaged and
newer-version files are rejected without changing existing data.

This is also how puzzles reach the desktop app. Browser storage cannot be read
directly by another app.

Result, 2026-12-28: passed in Chromium. The format, conflict rules and measurements are in
`docs/backup-format.md`. The backup module is a separate download of 74 KB gzipped, fetched
only when used, so the game's own download did not grow.

### Phase 4: portable scanner prototype

The highest-risk part, so start it as soon as phase 0 is done. The current scanner
needs a browser, and the earlier iOS Vision version misread 4 and 9 cells on the two
main fixtures.

- Input: decoded pixels. Output: 81 digits with confidence, or a clear rejection.
- Grid detection in Rust, scored by grid-line support rather than outline size.
- Digit recognition with a small 1–9 plus blank model. Evaluate RTen as the runtime;
  it is pure Rust and targets native and Wasm. `ocrs` is an alternative, but it calls
  itself an early preview and is built for general text.
- Grow the test set first: real phone photos with visible paper edges, rotation,
  shadows and varied fonts. Today it has five source images.
- Check licences for any model weights and training data.

**Gate:** both main fixtures match 81/81; no regression on any case the current
scanner reads correctly; fewer confident wrong digits than today on the new photos.

If it fails, desktop ships with manual entry, share links and backup import. Web keeps
its current scanner until the new one passes the same gate in browsers.

**Outcome:** `crates/sudoku-scan` passes on the fixtures, the development photos and the separate
evaluation photos. The web app uses it unless a build selects the previous reader. See
`docs/rust-scanner-evaluation.md`.

### Phase 5: Rune trial

One window with a playable board, using the real core and temporary storage. Pin one
Rune commit.

- Digits, notes, undo, mistake check, keyboard control, light and dark themes.
- The two bundled fonts.
- Pasting and opening an image, without scanning it.
- Headless render checks in CI on macOS and Linux.

**Gate, on macOS and Linux:**

- Keyboard-only play works, and a screen reader announces cells, values and mistakes.
- The timer pauses on focus loss and sleep.
- `rune bundle` produces an app that starts on a clean machine.
- Moving to a newer Rune commit needs only small changes.

If it fails, wrap the web app in Electron or Tauri instead. The core and backup format
still apply.

### Phase 6: desktop app

- `sudoku-store`: SQLite with the same header, move and timer separation as schema 3.
  One transaction per move, then `accept`.
- Six screens matching the web app: library, new puzzle, review, play, replay, attempts.
- Tokens from `app/styles/tokens.css` and `themes.css`, generated into Rust so colours
  have one source.
- Backup import and export, plus share links that always use the public web address.
- The phase 4 scanner, run off the UI thread, if it passed.

**Gate:** a backup round-trips web to desktop to web unchanged; killing the app
mid-move never loses or corrupts a saved move; the behaviour checklist passes on
macOS and Linux.

**Status:** part 1 is in [`desktop/`](../desktop/README.md): storage, library, new puzzle, review
and play. Part 2 added attempts, replay, rename and delete, share links and backup.
[Desktop and web, side by side](desktop-behaviour.md) is the behaviour checklist. It passes on
Linux; nobody has gone through it on a Mac yet.
Colours are written by hand in `theme.rs`, and a test compares each one with the web CSS. Two
copies of the app may be open at once; [the store](../desktop/sudoku-store/README.md) explains why
that is safe.

### Phase 7: release

- macOS signing and notarization, Linux packages.
- Signed updates through `rune-update`, tested from an older version.
- Crash reporting decision. Rune does not capture native crashes itself.

**Gate:** clean install, update and uninstall work on each system, and an update
preserves saved puzzles.

## Main risks

| Risk                                    | Response                                                          |
| --------------------------------------- | ----------------------------------------------------------------- |
| Portable scanner is not accurate enough | Prototype early; desktop can ship without it                      |
| Rune changes often or stalls            | Pin a commit, keep it out of `crates/`, keep a web-shell fallback |
| Two UIs drift apart                     | Shared core, shared tokens, one behaviour checklist               |
| Boundary cost creeps back               | Automated check on bytes per move                                 |
| Web migration damages saved puzzles     | No IndexedDB schema change in phase 2; backup before desktop      |

## Decisions

- **Systems:** macOS and Linux first. Windows is deferred, so avoid choices that rule it
  out, but do not test or package for it yet.
- **Scanning:** not required for the first desktop release.
- **Signing:** macOS testing on real hardware follows once there is a build to test.
  Notarized distribution needs an Apple Developer account before phase 7.
