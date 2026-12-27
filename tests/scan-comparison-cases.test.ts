import assert from 'node:assert/strict';
import { mkdtemp, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { fixtureCases, folderCases } from './scan-comparison-cases';

const rows = ['123456789', ...Array<string>(8).fill('000000000')];
const digits = rows.join('').split('').map(Number);

async function folder(manifest: unknown, labels: unknown) {
  const directory = await mkdtemp(path.join(tmpdir(), 'scan-cases-'));
  const files = [path.join(directory, 'manifest.json'), path.join(directory, 'labels.json')];
  await writeFile(files[0], JSON.stringify(manifest));
  await writeFile(files[1], JSON.stringify(labels));
  return { directory, read: (split?: string) => folderCases(files[0], files[1], split) };
}

test('the fixture set matches the original evaluation', async () => {
  const cases = await fixtureCases();
  assert.equal(cases.length, 13);
  assert.equal(cases.filter(({ expected }) => expected === null).length, 2);
});

test('labels may be rows, text, numbers, wrapped or a refusal', async () => {
  const { directory, read } = await folder(
    ['rows.jpg', 'text.jpg', 'numbers.jpg', 'nested.jpg', 'refuse.jpg'],
    {
      'rows.jpg': rows,
      'text.jpg': rows.join(''),
      'numbers.jpg': { digits },
      'nested.jpg': { board: rows.map((row) => row.split('').map(Number)) },
      'refuse.jpg': null,
    },
  );
  const cases = await read();
  assert.equal(cases[0].file, path.join(directory, 'rows.jpg'));
  assert.deepEqual(
    cases.map(({ expected }) => expected),
    [digits, digits, digits, digits, null],
  );
});

test('entries and labels in arrays are matched by ID', async () => {
  const { read } = await folder(
    { images: [{ id: 'a', file: 'images/1.jpg', category: 'shadow' }] },
    { labels: [{ id: 'a', rows }] },
  );
  const [found] = await read();
  assert.deepEqual([found.id, found.group, found.expected], ['a', 'shadow', digits]);
});

test('a split must be chosen, and only its entries are used', async () => {
  const { read } = await folder(
    [
      { id: 'a', file: '1.jpg', split: 'dev' },
      { id: 'b', file: '2.jpg', split: 'holdout' },
    ],
    { a: rows },
  );
  await assert.rejects(read(), /Choose one split/);
  await assert.rejects(read('test'), /no "test" split/);
  assert.deepEqual(
    (await read('dev')).map(({ id }) => id),
    ['a'],
  );
  await assert.rejects(read('holdout'), /No label for b/);
});
