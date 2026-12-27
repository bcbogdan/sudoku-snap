import { solveBoard } from './core';
import type { Board } from './sudoku';

self.onmessage = async (event: MessageEvent<{ id: number; clues: Board }>) => {
  const { id, clues } = event.data;
  try {
    self.postMessage({ id, result: await solveBoard(clues) });
  } catch (error) {
    self.postMessage({ id, error: error instanceof Error ? error.message : String(error) });
  }
};
