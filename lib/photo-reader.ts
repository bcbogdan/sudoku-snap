import type { Board } from './sudoku';

export interface PhotoReading {
  board: Board;
  /** Indices of cells the player should check, in ascending order. */
  uncertain: number[];
}

export type ReadPhoto = (
  file: File,
  progress: (message: string) => void,
  options?: { signal?: AbortSignal },
) => Promise<PhotoReading>;

/**
 * The one place that chooses a scanner. The comparison has to stay inline: the build then
 * drops the other branch, so that its files are neither bundled nor downloaded.
 */
export async function loadPhotoReader(): Promise<ReadPhoto> {
  const { readSudoku } =
    process.env.NEXT_PUBLIC_SUDOKU_SCANNER !== 'current'
      ? await import('./rust-photo-reader')
      : await import('./localSudokuReader');
  return readSudoku;
}
