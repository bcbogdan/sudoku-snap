import assert from 'node:assert/strict';
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fixtureCases, photoCases } from './scan-comparison-cases';

const clues = '123456789'.padEnd(81, '0');

async function withPhotos(
  labels: Record<string, object>,
  negatives: string[],
  check: (labelsFile: string, negatives: string) => Promise<void>,
) {
  const folder = await mkdtemp(path.join(tmpdir(), 'scan-cases-'));
  try {
    await mkdir(path.join(folder, 'negatives'));
    for (const name of negatives) await writeFile(path.join(folder, 'negatives', name), '');
    await writeFile(path.join(folder, 'labels.json'), JSON.stringify({ labels }));
    await check(path.join(folder, 'labels.json'), path.join(folder, 'negatives'));
  } finally {
    await rm(folder, { recursive: true });
  }
}

test('the fixture set matches the original evaluation', async () => {
  const cases = await fixtureCases();
  assert.equal(cases.length, 13);
  assert.equal(cases.filter(({ expected }) => expected === null).length, 2);
});

test('photos and negatives count once, whatever copies exist', async () => {
  await withPhotos(
    {
      'a/one.jpg': { clues, kind: 'clues only', clockwiseQuarterTurnsToUpright: 3 },
      'a/one-2000px.jpg': { clues },
      'a/two-crop.jpg': { clues },
    },
    ['board-2000px.jpg', 'board.jpg', 'page-crop.png', 'notes.txt'],
    async (labelsFile, negatives) => {
      const cases = await photoCases(labelsFile, negatives);
      assert.deepEqual(
        cases.map(({ id, group, quarterTurns }) => [id, group, quarterTurns]),
        [
          ['one', 'clues only', 3],
          ['two-crop', 'puzzle', 0],
          ['board', 'no sudoku', undefined],
          ['page-crop', 'no sudoku', undefined],
        ],
      );
      assert.equal(cases[0].file, path.join(path.dirname(labelsFile), 'a/one.jpg'));
      assert.deepEqual(cases[0].expected?.slice(0, 10), [1, 2, 3, 4, 5, 6, 7, 8, 9, 0]);
      assert.equal(cases[2].expected, null);
      assert.equal((await photoCases(labelsFile)).length, 2);
    },
  );
});

test('an incomplete label is an error', async () => {
  await withPhotos({ 'a.jpg': { clues: '123' } }, [], async (labelsFile) => {
    await assert.rejects(photoCases(labelsFile), /a\.jpg needs a label of 81 digits/);
  });
});
