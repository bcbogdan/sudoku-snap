import type { Attempt, Puzzle } from '../../lib/attempts';

/** The JSON fixtures in `benchmarks/fixtures/backup`, which the Rust tests share. */
export interface Collection {
  puzzles: Record<string, Omit<Puzzle, 'image'>>;
  photos?: Record<string, [type: string, bytes: number[]]>;
  attempts: Record<string, Attempt>;
}
export interface Conflicts {
  before: Collection;
  summary: Record<string, number>;
  after: Collection;
}
