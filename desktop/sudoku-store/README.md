# sudoku-store

Saved puzzles for the desktop app, in one SQLite file. It knows nothing about the interface.

- **Layout.** Puzzles, photos, attempt headers, moves and timers are separate tables, as in web
  storage schema 3, and hold every field of the `sudoku-core` records. Three things are extra:
  the photo's quarter turns, which the web app does not record and which are missing after a
  restore, the number of moves next to each attempt, and the app's settings.
- **One transaction per move.** `Store::record` reads the attempt's revision and play time, asks
  the caller to prepare the move, saves it and commits. Only then may the caller accept it. The
  work does not grow with the history. Play time alone is saved by `Store::add_time`.
- **Two copies of the app** may use the same file. SQLite allows one writer at a time, and every
  write names the revision it was based on. If another copy saved first the write fails with
  `StoreError::Changed` and nothing is lost. A lock file or D-Bus name would only be a promise;
  this holds even if a copy is killed.
- **Backups** are written to a hidden `.NAME.part` beside the destination and renamed once they
  are complete, so an older backup survives a failure. A restore is one transaction. It plans
  again inside it, and if the plan is no longer the one the player saw, saves nothing.
- **Removing** a puzzle names the contents the player agreed to lose, and is refused if they have
  changed since.
- **Versions.** `src/schema.rs` lists the migrations. They run in one transaction. A file from a
  newer version is refused before SQLite opens it, so not a byte changes.
- **Damage.** An unreadable puzzle or attempt is reported and skipped, never deleted.

The file is `puzzles.sqlite3` in `~/Library/Application Support/Sudoku Snap` on macOS and
`$XDG_DATA_HOME/sudoku-snap` or `~/.local/share/sudoku-snap` on Linux. Set `SUDOKU_DATA_DIR` to
use another folder. While the app runs, `-wal` and `-shm` files next to it belong to it: copy all
three, or none.
