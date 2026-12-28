import type { BackupReport, RestorePreview, RestoreSummary } from './backup-protocol';

const count = (value: number, one: string, many = `${one}s`) =>
  `${value.toLocaleString()} ${value === 1 ? one : many}`;

const puzzles = (value: number) => count(value, 'puzzle');
const attempts = (value: number) => count(value, 'attempt');

function both(puzzleCount: number, attemptCount: number) {
  if (!attemptCount) return puzzles(puzzleCount);
  if (!puzzleCount) return attempts(attemptCount);
  return `${puzzles(puzzleCount)} and ${attempts(attemptCount)}`;
}

export function fileSizeLabel(bytes: number) {
  if (bytes < 1000) return count(bytes, 'byte');
  if (bytes < 1_000_000) return `${Math.round(bytes / 1000)} KB`;
  return `${(bytes / 1_000_000).toFixed(bytes < 10_000_000 ? 1 : 0)} MB`;
}

export function backupContents(report: BackupReport) {
  const photos = report.photos ? `, ${count(report.photos, 'photo')}` : '';
  return `${puzzles(report.puzzles)}, ${attempts(report.attempts)}${photos}`;
}

export function backupWarnings({ damaged, unreadable, photosLeftOut }: BackupReport): string[] {
  const warnings: string[] = [];
  if (damaged)
    warnings.push(
      `${attempts(damaged)} with damaged moves ${damaged === 1 ? 'is' : 'are'} in the backup as saved. You can replay ${damaged === 1 ? 'it' : 'them'} after restoring, but not continue.`,
    );
  if (unreadable)
    warnings.push(
      `${count(unreadable, 'record')} ${unreadable === 1 ? 'is' : 'are'} too damaged to restore. What is left is in the file, in case it can be repaired later.`,
    );
  if (photosLeftOut)
    warnings.push(
      `${count(photosLeftOut, 'photo')} could not be read and ${photosLeftOut === 1 ? 'is' : 'are'} not in the backup. The clues are.`,
    );
  return warnings;
}

export function changesNothing(summary: RestoreSummary) {
  return !(
    summary.puzzlesAdded +
    summary.puzzlesBeside +
    summary.attemptsAdded +
    summary.attemptsBeside +
    summary.attemptsExtended
  );
}

/** Reads as what will happen before restoring, and as what happened after it. */
export function restoreLines(preview: RestorePreview, done: boolean): string[] {
  const { summary, damaged, unreadable } = preview;
  const will = done ? '' : 'will be ';
  const were = (value: number) => (done ? (value === 1 ? 'was ' : 'were ') : will);
  const lines: string[] = [];
  const added = summary.puzzlesAdded + summary.attemptsAdded;
  if (added)
    lines.push(`${both(summary.puzzlesAdded, summary.attemptsAdded)} ${were(added)}added.`);
  if (summary.attemptsExtended)
    lines.push(
      `${attempts(summary.attemptsExtended)} went further in the backup. The later moves ${were(2)}added.`,
    );
  if (summary.attemptsBeside)
    lines.push(
      `${attempts(summary.attemptsBeside)} continued differently here. The one${summary.attemptsBeside === 1 ? '' : 's'} from the backup ${were(summary.attemptsBeside)}added separately.`,
    );
  if (summary.puzzlesBeside)
    lines.push(
      `${puzzles(summary.puzzlesBeside)} changed here since the backup. The one${summary.puzzlesBeside === 1 ? '' : 's'} from the backup ${were(summary.puzzlesBeside)}added separately.`,
    );
  if (summary.puzzlesPresent + summary.attemptsPresent)
    lines.push(
      `${both(summary.puzzlesPresent, summary.attemptsPresent)} already here ${done ? 'stayed' : 'will stay'} as ${summary.puzzlesPresent + summary.attemptsPresent === 1 ? 'it is' : 'they are'}.`,
    );
  if (summary.puzzlesRenamed)
    lines.push(
      `${puzzles(summary.puzzlesRenamed)} ${summary.puzzlesRenamed === 1 ? 'has' : 'have'} another name in the backup. The name here ${done ? 'was kept' : 'will be kept'}.`,
    );
  if (damaged)
    lines.push(
      `${attempts(damaged)} in the backup ${damaged === 1 ? 'has' : 'have'} damaged moves. You can replay ${damaged === 1 ? 'it' : 'them'}, but not continue.`,
    );
  if (unreadable)
    lines.push(
      `${count(unreadable, 'record')} in the backup ${unreadable === 1 ? 'is' : 'are'} too damaged to restore. Keep the file in case ${unreadable === 1 ? 'it' : 'they'} can be repaired later.`,
    );
  return lines;
}
