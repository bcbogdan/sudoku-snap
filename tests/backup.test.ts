import 'fake-indexeddb/auto';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { beforeEach, test } from 'node:test';
import { cell, clues, makeAttempt, makePuzzle, solution } from '../benchmarks/data';
import type { Attempt } from '../lib/attempts';
import { createBackup } from '../lib/backup-create';
import { backupFailureMessage } from '../lib/backup-failure';
import { openBackup, previewRestore, restoreBackup } from '../lib/backup-restore';
import { changesNothing, restoreLines } from '../lib/backup-text';
import { database } from '../lib/database';
import { finished } from '../lib/restore-photos';
import { getAttempt, listAttempts, listPuzzles, recordMove, renamePuzzle } from '../lib/storage';
import { putAttempt, putPuzzle } from '../lib/storage-records';
import { backupFileName } from '../lib/use-backup';
import type { Collection, Conflicts } from './support/collection';

const fixture = (name: string) => readFileSync(`benchmarks/fixtures/backup/${name}`);
const fixtureFile = (name: string) => new Blob([fixture(name)]);
const fixtureJSON = <T>(name: string) => JSON.parse(fixture(name).toString()) as T;
const never = new AbortController().signal;
const quiet = () => {};
const allStores = [
  'puzzles',
  'puzzleSummaries',
  'attempts',
  'attemptMoves',
  'attemptSummaries',
  'timers',
];

async function change(work: (tx: IDBTransaction) => void) {
  const tx = (await database()).transaction(allStores, 'readwrite');
  work(tx);
  await finished(tx);
}
const clear = () => change((tx) => allStores.forEach((name) => tx.objectStore(name).clear()));
async function seed({ puzzles, photos, attempts }: Collection) {
  await change((tx) => {
    for (const puzzle of Object.values(puzzles)) {
      const [type, bytes] = photos?.[puzzle.id] ?? [];
      putPuzzle(
        tx,
        bytes ? { ...puzzle, image: new Blob([Uint8Array.from(bytes)], { type }) } : puzzle,
      );
    }
    for (const attempt of Object.values(attempts)) putAttempt(tx, attempt);
  });
}
async function saved(): Promise<Collection> {
  const collection: Required<Collection> = { puzzles: {}, photos: {}, attempts: {} };
  for (const { image, ...puzzle } of await listPuzzles()) {
    collection.puzzles[puzzle.id] = puzzle;
    if (image)
      collection.photos[puzzle.id] = [
        image.type,
        Array.from(new Uint8Array(await image.arrayBuffer())),
      ];
  }
  for (const attempt of await listAttempts()) collection.attempts[attempt.id] = attempt;
  return collection;
}
/** Every stored value, to prove that nothing at all was written. */
async function everything() {
  const tx = (await database()).transaction(allStores);
  const requests = allStores.map((name) => tx.objectStore(name).getAll());
  await finished(tx);
  return JSON.stringify(requests.map((request) => request.result));
}
async function restore(file: Blob) {
  const contents = await openBackup(file, quiet);
  const { summary } = await previewRestore(contents);
  return restoreBackup(file, contents, summary, quiet, never);
}

beforeEach(clear);

test('the everyday fixture restores exactly', async () => {
  const expected = fixtureJSON<Collection>('everyday.json');
  const { outcome, preview } = await restore(fixtureFile('everyday.sudokubackup'));
  assert.equal(outcome, 'restored');
  assert.deepEqual([preview.damaged, preview.unreadable], [1, 1]);
  assert.deepEqual(await saved(), expected);
});

test('saving the same collection writes the records the native core wrote', async () => {
  const expected = fixtureJSON<Collection>('everyday.json');
  await seed(expected);
  await change((tx) =>
    tx.objectStore('attempts').add({ id: 'unreadable-attempt', puzzleId: 'weekend' }),
  );
  const { file, report } = await createBackup(1_790_000_000_000, quiet);
  assert.deepEqual(report, {
    puzzles: 3,
    attempts: 5,
    photos: 2,
    damaged: 1,
    unreadable: 1,
    photosLeftOut: 0,
  });
  const native = fixture('everyday.sudokubackup').toString('latin1');
  const web = Buffer.from(await file.arrayBuffer()).toString('latin1');
  // Records may come in another order, and unreadable ones hold whatever the host had.
  const blocks = (text: string) =>
    text.match(/\{"id":"(?!unreadable)[\s\S]*?\]\}?(?=[\s\S]{4})/g)!.sort();
  assert.equal(blocks(web).length, 8);
  assert.deepEqual(blocks(web), blocks(native));
  await clear();
  await restore(file);
  assert.deepEqual(await saved(), expected);
});

test('the conflicts fixture gives the shared result, and nothing changes the second time', async () => {
  const { before, summary, after } = fixtureJSON<Conflicts>('conflicts.json');
  await seed(before);
  const file = fixtureFile('conflicts.sudokubackup');
  assert.deepEqual((await restore(file)).preview.summary, summary);
  const now = await saved();
  assert.deepEqual(now.puzzles, after.puzzles);
  assert.deepEqual(now.attempts, after.attempts);

  const stored = await everything();
  const again = await restore(file);
  assert.ok(changesNothing(again.preview.summary));
  assert.equal(await everything(), stored);
});

test('a 1,000-move game can be continued after a round trip', async () => {
  const attempt = makeAttempt(1000, 1);
  await change((tx) => {
    putPuzzle(tx, makePuzzle(1));
    putAttempt(tx, attempt);
  });
  const { file } = await createBackup(0, quiet);
  assert.ok(file.size < 60_000, `${file.size} bytes`);
  await clear();
  await restore(file);
  const restored = (await getAttempt(attempt.id))!;
  assert.deepEqual(restored, attempt);
  const moved = await recordMove(restored, cell, solution[cell], false, true);
  assert.equal(moved.moves.length, 1001);
});

test('leftovers of damaged attempts are counted, and one lost photo does not stop a backup', async () => {
  await change((tx) => {
    putPuzzle(tx, { ...makePuzzle(1), image: new Blob(['not a photo'], { type: 'image/png' }) });
    putAttempt(tx, makeAttempt(3, 1));
    tx.objectStore('attemptMoves').delete(['attempt-1', 1]);
    tx.objectStore('attemptMoves').add({ attemptId: 'moves only', index: 0 });
    tx.objectStore('attemptMoves').add({ attemptId: 'moves only', index: 1 });
    tx.objectStore('timers').add({ id: 'timer only' });
    tx.objectStore('puzzleSummaries').add({ id: 'summary only', name: 'Lost' });
  });
  const { file, report } = await createBackup(0, quiet);
  assert.deepEqual(report, {
    puzzles: 1,
    attempts: 0,
    photos: 0,
    damaged: 0,
    unreadable: 4,
    photosLeftOut: 1,
  });
  const text = Buffer.from(await file.arrayBuffer()).toString();
  for (const id of ['attempt-1', 'moves only', 'timer only', 'summary only'])
    assert.ok(text.includes(`{"id":"${id}","saved":`), id);
});

test('a healthy copy is added beside an attempt that is damaged here', async () => {
  await change((tx) => {
    putPuzzle(tx, makePuzzle(1));
    putAttempt(tx, makeAttempt(3, 1));
  });
  const { file } = await createBackup(0, quiet);
  await change((tx) => tx.objectStore('attemptMoves').delete(['attempt-1', 1]));
  const { preview } = await restore(file);
  assert.equal(preview.summary.attemptsBeside, 1);
  const db = await database();
  const ids = db.transaction('attempts').objectStore('attempts').getAllKeys();
  await new Promise((resolve) => (ids.onsuccess = resolve));
  assert.equal(ids.result.length, 2);
  const copy = ids.result.find((id) => id !== 'attempt-1') as string;
  assert.equal((await getAttempt(copy))!.moves.length, 3);
  assert.ok(changesNothing((await restore(file)).preview.summary));
});

test('a restore stops if the puzzles changed after the preview', async () => {
  const file = fixtureFile('conflicts.sudokubackup');
  const contents = await openBackup(file, quiet);
  const { summary } = await previewRestore(contents);
  const { before } = fixtureJSON<Conflicts>('conflicts.json');
  await seed(before);
  const stored = await everything();
  const { outcome, preview } = await restoreBackup(file, contents, summary, quiet, never);
  assert.equal(outcome, 'changed');
  assert.equal(await everything(), stored);
  // Agreeing to the new preview works without opening the file again.
  const second = await restoreBackup(file, contents, preview.summary, quiet, never);
  assert.equal(second.outcome, 'restored');
});

for (const step of ['Copying your photos…', 'Saving your puzzles…', 'Saving your attempts…'])
  test(`cancelling while ${step.toLowerCase()} leaves everything as it was`, async () => {
    await change((tx) => putPuzzle(tx, makePuzzle(1)));
    const stored = await everything();
    const file = fixtureFile('everyday.sudokubackup');
    const contents = await openBackup(file, quiet);
    const { summary } = await previewRestore(contents);
    const controller = new AbortController();
    const cancel = (progress: { step: string }) => {
      if (progress.step === step) controller.abort();
    };
    await assert.rejects(restoreBackup(file, contents, summary, cancel, controller.signal), {
      name: 'AbortError',
    });
    assert.equal(await everything(), stored);
    assert.ok(!(await indexedDB.databases()).some(({ name }) => name === 'sudoku-restore'));
  });

test('a write that fails part way leaves everything as it was and is explained', async () => {
  await change((tx) => putPuzzle(tx, makePuzzle(1)));
  const stored = await everything();
  const put = IDBObjectStore.prototype.put;
  let writes = 0;
  IDBObjectStore.prototype.put = function (...args) {
    if (this.name === 'attemptSummaries' && ++writes === 3)
      throw new DOMException('Full', 'QuotaExceededError');
    return put.apply(this, args);
  };
  try {
    await assert.rejects(restore(fixtureFile('everyday.sudokubackup')), (error) => {
      assert.match(backupFailureMessage(error), /not enough space.*nothing was changed/);
      return true;
    });
  } finally {
    IDBObjectStore.prototype.put = put;
  }
  assert.equal(await everything(), stored);
});

test('damaged, incomplete, newer and unrelated files are refused with a plain reason', async () => {
  const good = fixture('everyday.sudokubackup');
  const changed = Buffer.from(good);
  changed[good.length >> 1] ^= 1;
  const cases: [Uint8Array<ArrayBuffer>, RegExp][] = [
    [new Uint8Array(changed), /is damaged/],
    [new Uint8Array(good.subarray(0, good.length - 1)), /is incomplete/],
    [new Uint8Array(fixture('newer-version.sudokubackup')), /newer version/],
    [new TextEncoder().encode('Dear diary'), /not a Sudoku Snap backup/],
    [new Uint8Array(), /not a Sudoku Snap backup/],
  ];
  for (const [bytes, reason] of cases)
    await assert.rejects(openBackup(new Blob([bytes]), quiet), (error) => {
      assert.match(backupFailureMessage(error), reason);
      return true;
    });
});

test('a renamed puzzle keeps the name it has here', async () => {
  await change((tx) => putPuzzle(tx, makePuzzle(1)));
  const { file } = await createBackup(0, quiet);
  await renamePuzzle((await listPuzzles())[0], 'My name');
  const { preview } = await restore(file);
  assert.deepEqual(restoreLines(preview, true), [
    '1 puzzle already here stayed as it is.',
    '1 puzzle has another name in the backup. The name here was kept.',
  ]);
  assert.equal((await listPuzzles())[0].name, 'My name');
});

test('time played after the backup is not lost or taken back', async () => {
  const early: Attempt = { ...makeAttempt(2, 1), activeMs: 5000 };
  await change((tx) => {
    putPuzzle(tx, { ...makePuzzle(1), clues });
    putAttempt(tx, early);
  });
  const { file } = await createBackup(0, quiet);
  const timer = { id: early.id, completedAt: null, durationMs: null, fallbackMs: 0 };
  const setTime = (activeMs: number) =>
    change((tx) => tx.objectStore('timers').put({ ...timer, activeMs }));
  await setTime(9000);
  assert.ok(changesNothing((await restore(file)).preview.summary));
  assert.equal((await getAttempt(early.id))!.activeMs, 9000);
  await setTime(1000);
  assert.equal((await restore(file)).preview.summary.attemptsExtended, 1);
  assert.equal((await getAttempt(early.id))!.activeMs, 5000);
});

test('file names carry the date where the player is', () => {
  assert.equal(backupFileName(new Date(2026, 0, 5, 23, 59)), 'sudoku-snap-2026-01-05.sudokubackup');
});
