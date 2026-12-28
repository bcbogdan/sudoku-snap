//! Made-up puzzles and games.
use sudoku_core::{
    board::{Board, CellIndex, Digit},
    puzzle::{DraftPuzzle, FinalizedPuzzle},
    record::{AttemptRecord, PuzzleRecord, PuzzleStatus},
    session::{Command, CommandContext, SavedTiming, Session},
};

pub const CLUES: &str =
    "530070000600195000098000060800060003400803001700020006060000280000419005000080079";
pub const OTHER_CLUES: &str =
    "030070000600195000098000060800060003400803001700020006060000280000419005000080079";
pub const EPOCH: u64 = 1_790_000_000_000;

pub fn puzzle(id: &str, name: &str, clues: &str, status: PuzzleStatus) -> PuzzleRecord {
    PuzzleRecord {
        id: id.into(),
        name: name.into(),
        created_at: EPOCH,
        updated_at: EPOCH + 60_000,
        clues: Board::parse(clues).unwrap(),
        status,
        uncertain: vec![],
        revision: 1,
        share_key: None,
    }
}

pub struct Game {
    session: Session,
    solution: Board,
    clues: Board,
    clock: u64,
}
impl Game {
    pub fn new(id: &str, puzzle: &PuzzleRecord) -> Self {
        let playable = playable(puzzle);
        Self {
            session: Session::new(id.into(), &playable, EPOCH).unwrap(),
            solution: playable.solution().clone(),
            clues: puzzle.clues.clone(),
            clock: 0,
        }
    }
    pub fn play(&mut self, command: Command) -> &mut Self {
        self.clock += 1_500;
        let context = CommandContext {
            at: EPOCH + self.clock * 2,
            saved_timing: Some(SavedTiming {
                active_ms: self.clock,
                last_active_end: Some(EPOCH + self.clock * 2),
            }),
            focused_interval: None,
            normalize_legacy_time: true,
        };
        let candidate = self.session.prepare(command, context).unwrap();
        self.session.accept(candidate).unwrap();
        self
    }
    pub fn enter(&mut self, cell: usize, value: u8) -> &mut Self {
        self.play(Command::SetEntry {
            cell: CellIndex::new(cell).unwrap(),
            value: Digit::new(value).unwrap(),
            check: true,
        })
    }
    pub fn note(&mut self, cell: usize, value: u8) -> &mut Self {
        self.play(Command::ToggleNote {
            cell: CellIndex::new(cell).unwrap(),
            value: Digit::new(value).unwrap(),
        })
    }
    pub fn undo(&mut self) -> &mut Self {
        self.play(Command::Undo)
    }
    pub fn solve(&mut self) -> &mut Self {
        for cell in 0..81 {
            if self.clues.cells()[cell] == 0
                && self.session.current().board.cells()[cell] != self.solution.cells()[cell]
            {
                self.enter(cell, self.solution.cells()[cell]);
            }
        }
        self
    }
    pub fn record(&self) -> AttemptRecord {
        self.session.export_record()
    }
}

pub fn playable(puzzle: &PuzzleRecord) -> FinalizedPuzzle {
    DraftPuzzle::new(puzzle.id.clone(), "Puzzle", puzzle.clues.clone(), 0)
        .unwrap()
        .finalize(0)
        .unwrap()
}
