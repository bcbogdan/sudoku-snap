import init, { generate, Level, solve as solveInCore } from './core-wasm/sudoku_wasm.js';
import type { Difficulty } from './difficulty';
import { solve as solveInTypeScript, type Board } from './sudoku';

// Temporary fallback while the shared Rust core proves itself in production. Remove it
// together with the TypeScript rules; two engines must not become permanent.
export const usesTypeScriptEngine = process.env.NEXT_PUBLIC_SUDOKU_ENGINE === 'typescript';

export type Solved = { count: number; solution: Board | null };

let ready: Promise<unknown> | undefined;
export async function loadCore(): Promise<void> {
  ready ??= init();
  try {
    await ready;
  } catch (cause) {
    // Usually a dropped connection, so let the next action download it again.
    ready = undefined;
    throw new Error('Could not load the game. Check your connection and try again.', { cause });
  }
}

/** Rejects when the board is too ambiguous to check within the search budget. */
export async function solveBoard(clues: Board): Promise<Solved> {
  return usesTypeScriptEngine ? solveInTypeScript(clues) : solveWithCore(clues);
}

export async function solveWithCore(clues: Board): Promise<Solved> {
  await loadCore();
  const [count, ...solution] = solveInCore(Uint8Array.from(clues));
  return { count, solution: solution.length ? solution : null };
}

const levels: Record<Difficulty, Level> = {
  easy: Level.Easy,
  medium: Level.Medium,
  hard: Level.Hard,
  expert: Level.Expert,
};

/** Always runs in the Rust core; the TypeScript engine has no generator. */
export async function generateWithCore(difficulty: Difficulty, seed: bigint): Promise<Board> {
  await loadCore();
  return Array.from(generate(levels[difficulty], seed));
}
