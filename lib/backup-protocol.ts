export interface Progress {
  step: string;
  done: number;
  total: number;
}

export interface BackupReport {
  puzzles: number;
  attempts: number;
  photos: number;
  /** Attempts whose moves do not add up. They are restored as they are. */
  damaged: number;
  /** Records too damaged to restore. What is left of them is in the file. */
  unreadable: number;
  photosLeftOut: number;
}

/** Mirrors `Summary` in `crates/sudoku-core/src/backup/restore.rs`. */
export interface RestoreSummary {
  puzzlesAdded: number;
  puzzlesBeside: number;
  puzzlesPresent: number;
  puzzlesRenamed: number;
  attemptsAdded: number;
  attemptsBeside: number;
  attemptsExtended: number;
  attemptsPresent: number;
}

export interface RestorePreview {
  createdAt: number;
  damaged: number;
  unreadable: number;
  summary: RestoreSummary;
}

export type BackupRequest =
  | { type: 'create'; createdAt: number }
  | { type: 'open'; file: Blob }
  | { type: 'restore' }
  | { type: 'cancel' };

export type BackupReply =
  | { type: 'progress'; progress: Progress }
  | { type: 'created'; file: Blob; report: BackupReport }
  | { type: 'opened'; preview: RestorePreview }
  /** Nothing was saved, because the puzzles here changed since the preview. */
  | { type: 'changed'; preview: RestorePreview }
  | { type: 'restored'; preview: RestorePreview }
  | { type: 'cancelled' }
  | { type: 'error'; message: string };

export const backupDownloadFailed =
  'Could not load what backups need. Check your connection and try again.';
