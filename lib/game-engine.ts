import {
  activeDuration,
  applyMove,
  applyUndo,
  initialPosition,
  type Attempt,
  type Move,
  type Puzzle,
} from './attempts';
import { loadCore, usesTypeScriptEngine } from './core';
import { GameSession, MoveKind, startAttempt } from './core-wasm/sudoku_wasm.js';
import type { Board } from './sudoku';

export interface MoveInput {
  cell: number;
  value: number;
  note: boolean;
  check: boolean;
  undo: boolean;
  at: number;
}
export interface PreparedMove {
  attempt: Attempt;
  /** Call once durable, with the history identity the attempt was saved under. */
  commit(historyId: string): void;
  discard(): void;
}
export interface GameEngine {
  prepare(
    puzzle: Puzzle,
    attempt: Attempt,
    historyId: string,
    solution: Board | null,
    input: MoveInput,
  ): PreparedMove;
  start(puzzle: Puzzle, id: string, at: number): { puzzle: Puzzle; attempt: Attempt };
}

export function createTypeScriptEngine(): GameEngine {
  return {
    prepare(puzzle, attempt, _historyId, solution, input) {
      const timed =
        attempt.activeMs === undefined
          ? { ...attempt, activeMs: activeDuration(attempt) }
          : attempt;
      if (!input.undo && !solution) throw new Error('Invalid puzzle.');
      const updated = input.undo
        ? applyUndo(timed, input.at)
        : applyMove(
            timed,
            puzzle.clues,
            solution!,
            input.cell,
            input.value,
            input.note,
            input.check,
            input.at,
          );
      return { attempt: updated, commit() {}, discard() {} };
    },
    start(puzzle, id, at) {
      return {
        puzzle: { ...puzzle, status: 'ready', updatedAt: at, revision: puzzle.revision + 1 },
        attempt: {
          id,
          puzzleId: puzzle.id,
          startedAt: at,
          completedAt: null,
          durationMs: null,
          activeMs: 0,
          initial: initialPosition(puzzle.clues),
          moves: [],
          revision: 0,
        },
      };
    },
  };
}

type Projection = {
  header: Pick<Attempt, 'revision' | 'completedAt' | 'durationMs' | 'activeMs'>;
  move: Move | null;
};

export function createRustEngine(): GameEngine {
  // One resident session keeps history inside Wasm between moves. Every saved change to an
  // attempt gives it a new historyId, so a match proves the session is current. Focused
  // time is saved separately and far more often, so it is passed with each move instead.
  let resident: { attemptId: string; historyId: string; session: GameSession } | undefined;
  let latest: symbol | undefined;
  const release = () => {
    resident?.session.free();
    resident = undefined;
  };
  return {
    prepare(puzzle, attempt, historyId, _solution, input) {
      if (resident?.attemptId !== attempt.id || resident.historyId !== historyId) {
        release();
        const { activeMs: _active, lastActiveEnd: _end, ...record } = attempt;
        try {
          const session = GameSession.restore(
            puzzle.id,
            Uint8Array.from(puzzle.clues),
            JSON.stringify(record),
          );
          resident = { attemptId: attempt.id, historyId, session };
        } catch (cause) {
          throw new Error(
            'The saved moves of this attempt do not add up, so it cannot be continued. You can still replay it or start a new attempt.',
            { cause },
          );
        }
      }
      const current = resident;
      const token = (latest = Symbol());
      const projected = current.session.prepare(
        input.undo ? MoveKind.Undo : input.note && input.value ? MoveKind.Note : MoveKind.Entry,
        input.cell,
        input.value,
        input.check,
        input.at,
        attempt.activeMs,
        attempt.lastActiveEnd,
      );
      let updated = attempt;
      if (projected !== undefined) {
        const { header, move } = JSON.parse(projected) as Projection;
        updated = {
          ...attempt,
          ...header,
          moves: move ? [...attempt.moves, move] : attempt.moves,
        };
      }
      return {
        attempt: updated,
        commit(savedHistoryId) {
          if (latest !== token || resident !== current)
            throw new Error('A newer move replaced this one before it was accepted.');
          try {
            current.session.commit();
            current.historyId = savedHistoryId;
          } catch (error) {
            release();
            throw error;
          }
        },
        // The session drops an uncommitted move when it prepares the next one.
        discard() {},
      };
    },
    start(puzzle, id, at) {
      return {
        puzzle: { ...puzzle, status: 'ready', updatedAt: at, revision: puzzle.revision + 1 },
        attempt: JSON.parse(
          startAttempt(puzzle.id, Uint8Array.from(puzzle.clues), id, at),
        ) as Attempt,
      };
    },
  };
}

let engine: Promise<GameEngine> | undefined;
export function getGameEngine(): Promise<GameEngine> {
  if (usesTypeScriptEngine) return (engine ??= Promise.resolve(createTypeScriptEngine()));
  engine ??= loadCore().then(createRustEngine);
  void engine.catch(() => {
    engine = undefined;
  });
  return engine;
}
