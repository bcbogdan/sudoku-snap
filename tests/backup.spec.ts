import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { cell, clues, epoch, makeAttempt, makePuzzle, solution } from '../benchmarks/data';
import { applyMove, applyUndo, initialPosition, type Attempt, type Puzzle } from '../lib/attempts';
import { puzzleShareURL } from '../lib/sharing';
import { BackupFile } from './support/backup-file';
import type { Collection, Conflicts } from './support/collection';
import { eraseGames, openBlank, readGames, seedGames } from './support/saved-games';

const fixturePath = (name: string) => `benchmarks/fixtures/backup/${name}`;
const fixtureJSON = <T>(name: string) => JSON.parse(readFileSync(fixturePath(name), 'utf8')) as T;
const panel = (page: Page) => page.locator('#backup');
const chooseFile = (page: Page, file: string | Buffer) =>
  panel(page)
    .locator('input[type="file"]')
    .setInputFiles(
      typeof file === 'string'
        ? file
        : { name: 'test.sudokubackup', mimeType: 'application/octet-stream', buffer: file },
    );
const restoreButton = (page: Page) =>
  panel(page).getByRole('button', { name: 'Restore', exact: true });

async function openLibrary(page: Page) {
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'My puzzles' })).toBeVisible();
}
async function restore(page: Page, file: string | Buffer) {
  await chooseFile(page, file);
  await restoreButton(page).click();
  await expect(panel(page).getByText('Your backup is restored')).toBeVisible();
}
async function saveBackup(page: Page) {
  await panel(page).getByRole('button', { name: 'Back up' }).click();
  const link = panel(page).getByRole('link', { name: 'Save backup file' });
  const [download] = await Promise.all([page.waitForEvent('download'), link.click()]);
  const today = await page.evaluate(() => new Date().toLocaleDateString('sv'));
  expect(download.suggestedFilename()).toBe(`sudoku-snap-${today}.sudokubackup`);
  return readFileSync(await download.path());
}

function game(id: string, steps: (play: Play) => void, startedAt = epoch): Attempt {
  let attempt: Attempt = {
    id,
    puzzleId: 'photo',
    startedAt,
    completedAt: null,
    durationMs: null,
    activeMs: 0,
    initial: initialPosition(clues),
    moves: [],
    revision: 0,
  };
  let at = startedAt;
  const next = (change: (attempt: Attempt, at: number) => Attempt) => {
    at += 2000;
    attempt = change({ ...attempt, activeMs: at - startedAt, lastActiveEnd: at }, at);
  };
  steps({
    enter: (cell, value) =>
      next((now, at) => applyMove(now, clues, solution, cell, value, false, true, at)),
    note: (cell, value) =>
      next((now, at) => applyMove(now, clues, solution, cell, value, true, true, at)),
    undo: () => next(applyUndo),
  });
  return attempt;
}
interface Play {
  enter(cell: number, value: number): void;
  note(cell: number, value: number): void;
  undo(): void;
}
/** Reports only whether it matches: the full text of a history would bury the result. */
async function expectSameGames(page: Page, before: string) {
  expect((await readGames(page)) === before, 'saved games are unchanged').toBe(true);
}
const wrong = (solution[cell] % 9) + 1;

/** Enough moves that saving them takes a few seconds, so there is a middle to stop in. */
function largeBackup() {
  const file = new BackupFile(epoch);
  for (let index = 0; index < 60; index++) {
    file.puzzle({ ...makePuzzle(index), id: `large-${index}`, updatedAt: epoch + index });
    file.attempt({
      id: `large-attempt-${index}`,
      puzzleId: `large-${index}`,
      startedAt: epoch,
      activeMs: 1_000_000,
      moves: Array.from({ length: 1000 }, (_, move) => [
        0,
        cell,
        move % 2 ? 0 : solution[cell],
        epoch + move,
        move,
      ]),
    });
  }
  return file.finish();
}

test('back up, clear and restore reproduces every record and photo exactly', async ({ page }) => {
  // One game played in the app, so its records are not only the ones this test imagines.
  await page.goto(puzzleShareURL('http://127.0.0.1:3187', clues, 'Played here'));
  await page.getByRole('button', { name: 'Confirm clues & play' }).click();
  await page.locator('#cell-0').click();
  await page.keyboard.press('8');
  await page.keyboard.press('n');
  await page.locator('#cell-1').click();
  await page.keyboard.press('5');
  await page.getByRole('button', { name: 'Undo move' }).click();
  await expect(page.getByText('Saved', { exact: true })).toBeVisible();
  await page.getByRole('link', { name: 'All attempts' }).click();
  await page.getByRole('button', { name: /Rename|Edit/ }).click();
  await page.getByRole('textbox').fill('Renamed here');
  await page.getByRole('button', { name: 'Save' }).click();
  await expect(page.getByRole('heading', { name: 'Renamed here' })).toBeVisible();

  await openBlank(page);
  const photo: Puzzle = { ...makePuzzle(1), id: 'photo', name: 'Café 🧩 数独', revision: 4 };
  const draft: Puzzle = {
    ...makePuzzle(2),
    id: 'draft',
    status: 'draft',
    uncertain: [3, 40],
    clues: clues.map((value, index) => (index === 1 ? 9 : value)),
  };
  const long = { ...makeAttempt(1000), id: 'long', puzzleId: 'photo' };
  const playing = game('playing', (play) => {
    play.note(cell, 1);
    play.note(cell, 2);
    play.enter(cell, wrong);
    play.undo();
    play.undo();
  });
  const finished = game('finished', (play) => {
    play.enter(cell, wrong);
    solution.forEach((value, index) => clues[index] || play.enter(index, value));
  });
  expect(finished.completedAt).not.toBeNull();
  const untouched = game('untouched', () => {});
  await seedGames(
    page,
    [photo, draft, { ...makePuzzle(3), id: 'plain' }],
    [long, playing, finished, untouched],
    ['photo', 'draft'].map((puzzleId, index) => ({
      puzzleId,
      type: index ? 'image/png' : 'image/jpeg',
      base64: readFileSync(
        index ? fixturePath('square.png') : 'tests/fixtures/original.jpeg',
        'base64',
      ),
    })),
  );
  const before = await readGames(page);

  await openLibrary(page);
  const file = await saveBackup(page);
  // The photo is in the file as it was, not converted or encoded.
  expect(file.includes(readFileSync('tests/fixtures/original.jpeg'))).toBe(true);

  await openBlank(page);
  await eraseGames(page);
  await openLibrary(page);
  await expect(page.getByText('A place for every puzzle.')).toBeVisible();
  await chooseFile(page, file);
  await expect(panel(page)).toContainText('4 puzzles and 5 attempts will be added.');
  await restoreButton(page).click();
  await expect(panel(page)).toContainText('4 puzzles and 5 attempts were added.');
  await expect(page.locator('.kit-puzzle-card')).toHaveCount(4);
  await openBlank(page);
  await expectSameGames(page, before);

  await page.goto('/?puzzle=photo&attempt=long');
  await expect(page.locator(`#cell-${cell}`)).toHaveAttribute('data-value', '0');
  await page.locator(`#cell-${cell}`).click();
  await page.keyboard.press(String(solution[cell]));
  await expect(page.locator(`#cell-${cell}`)).toHaveAttribute('data-value', `${solution[cell]}`);
  await page.getByRole('button', { name: 'Move history', exact: true }).click();
  await expect(page.getByText('Move 1001 of 1001', { exact: false })).toBeVisible();
  await page.goto('/?puzzle=draft');
  await expect(page.getByText('Compare original photo')).toBeVisible();
});

test('files from the native core restore the same in a browser, and only once', async ({
  page,
}) => {
  await openLibrary(page);
  await restore(page, fixturePath('everyday.sudokubackup'));
  await expect(panel(page)).toContainText('damaged moves');
  await expect(panel(page)).toContainText('too damaged to restore');
  const everyday = fixtureJSON<Collection>('everyday.json');
  const saved = JSON.parse(await readGames(page)) as {
    puzzles: { id: string; photo?: { type: string; size: number } }[];
    attempts: { id: string; moveCount: number }[];
  };
  expect(saved.puzzles.map(({ id }) => id)).toEqual(Object.keys(everyday.puzzles));
  for (const { id, photo } of saved.puzzles)
    expect(photo && [photo.type, photo.size]).toEqual(
      everyday.photos![id] && [everyday.photos![id][0], everyday.photos![id][1].length],
    );
  for (const { id, moveCount } of saved.attempts)
    expect(moveCount).toBe(everyday.attempts[id].moves.length);

  await panel(page).getByRole('button', { name: 'Close' }).click();
  const before = await readGames(page);
  await chooseFile(page, fixturePath('everyday.sudokubackup'));
  await expect(panel(page)).toContainText('Nothing to restore');
  await expect(restoreButton(page)).toHaveCount(0);
  await expectSameGames(page, before);
});

test('conflicts are listed first, and both versions are kept', async ({ page }) => {
  const { before, after } = fixtureJSON<Conflicts>('conflicts.json');
  await openLibrary(page);
  await openBlank(page);
  await seedGames(page, Object.values(before.puzzles), Object.values(before.attempts));
  const seeded = await readGames(page);
  await openLibrary(page);
  await chooseFile(page, fixturePath('conflicts.sudokubackup'));
  for (const line of [
    '1 puzzle and 2 attempts will be added.',
    '2 attempts went further in the backup.',
    '2 attempts continued differently here.',
    '2 puzzles changed here since the backup.',
    '1 puzzle has another name in the backup. The name here will be kept.',
  ])
    await expect(panel(page)).toContainText(line);
  await expectSameGames(page, seeded);
  await restoreButton(page).click();
  await expect(panel(page)).toContainText('Your backup is restored');
  const saved = JSON.parse(await readGames(page)) as Record<string, { id: string }[]>;
  expect(saved.puzzles.map(({ id }) => id)).toEqual(Object.keys(after.puzzles).sort());
  expect(saved.attempts.map(({ id }) => id)).toEqual(Object.keys(after.attempts).sort());
});

test('damaged, cut off, newer and unrelated files are refused and change nothing', async ({
  page,
}) => {
  await openLibrary(page);
  await restore(page, fixturePath('conflicts.sudokubackup'));
  const before = await readGames(page);
  const good = readFileSync(fixturePath('everyday.sudokubackup'));
  const damaged = Buffer.from(good);
  damaged[3000] ^= 4;
  for (const [file, reason] of [
    [damaged, 'This backup is damaged'],
    [good.subarray(0, 4000), 'This backup is incomplete'],
    [fixturePath('newer-version.sudokubackup'), 'made by a newer version'],
    ['tests/fixtures/original.jpeg', 'not a Sudoku Snap backup'],
  ] as const) {
    await chooseFile(page, file);
    await expect(panel(page).getByRole('alert')).toContainText(`Nothing was restored. `);
    await expect(panel(page).getByRole('alert')).toContainText(reason);
  }
  await expectSameGames(page, before);
});

test('running out of space is explained and changes nothing', async ({ page }) => {
  // Set before anything is saved, because Chromium remembers the space left after a write.
  const devtools = await page.context().newCDPSession(page);
  const origin = 'http://127.0.0.1:3187';
  await devtools.send('Storage.overrideQuotaForOrigin', { origin, quotaSize: 6_000_000 });
  await openLibrary(page);
  await restore(page, fixturePath('conflicts.sudokubackup'));
  const before = await readGames(page);
  const file = new BackupFile(epoch);
  for (let index = 0; index < 4; index++) {
    file.puzzle({ ...makePuzzle(index), updatedAt: epoch + index });
    const photo = Buffer.alloc(3_000_000, index + 1);
    photo.set([0xff, 0xd8, 0xff]);
    file.photo(`puzzle-${index}`, 'image/jpeg', photo);
  }
  const backup = file.finish();
  await chooseFile(page, backup);
  await restoreButton(page).click();
  await expect(panel(page).getByRole('alert')).toContainText('not enough space');
  await expectSameGames(page, before);
  await devtools.send('Storage.overrideQuotaForOrigin', { origin });
  await chooseFile(page, backup);
  await restoreButton(page).click();
  await expect(panel(page)).toContainText('4 puzzles were added.');
});

test('a tab closed or cancelled while saving leaves nothing behind', async ({ page, context }) => {
  await openLibrary(page);
  await restore(page, fixturePath('conflicts.sudokubackup'));
  const before = await readGames(page);
  const large = largeBackup();
  const startSaving = async (tab: Page) => {
    await chooseFile(tab, large);
    await restoreButton(tab).click();
    await expect(panel(tab).getByRole('status')).toHaveText('Saving your attempts…');
  };

  const closing = await context.newPage();
  await openLibrary(closing);
  await startSaving(closing);
  await closing.close();
  await expectSameGames(page, before);

  await startSaving(page);
  await panel(page).getByRole('button', { name: 'Cancel' }).click();
  await expect(panel(page)).toContainText('Your puzzles are as they were.');
  await expectSameGames(page, before);
  const databases = await page.evaluate(() => indexedDB.databases());
  expect(databases.map(({ name }) => name)).toEqual(['sudoku-local']);
});

test('a second tab cannot restore at the same time or slip changes past the preview', async ({
  page,
  context,
}) => {
  await openLibrary(page);
  const other = await context.newPage();
  await openLibrary(other);
  await chooseFile(page, fixturePath('conflicts.sudokubackup'));
  await expect(restoreButton(page)).toBeVisible();
  await restore(other, fixturePath('conflicts.sudokubackup'));

  await restoreButton(page).click();
  await expect(panel(page).getByRole('alert')).toContainText('changed in another tab');
  await expect(panel(page)).toContainText('Nothing to restore');

  await chooseFile(other, largeBackup());
  await restoreButton(other).click();
  await expect(panel(other).getByRole('status')).toHaveText('Saving your attempts…');
  await panel(page).getByRole('button', { name: 'Close' }).click();
  await chooseFile(page, fixturePath('everyday.sudokubackup'));
  await expect(panel(other)).toContainText('Your backup is restored', { timeout: 60_000 });
  await restoreButton(page).click();
  await expect(panel(page)).toContainText('Your backup is restored');
});

test('a game open in another tab is never overwritten by a restore', async ({ page, context }) => {
  const long = { ...makeAttempt(4), id: 'open-game', puzzleId: 'puzzle-1' };
  const short = { ...makeAttempt(2), id: 'open-game', puzzleId: 'puzzle-1' };
  await openLibrary(page);
  await openBlank(page);
  await seedGames(page, [makePuzzle(1)], [long]);
  await openLibrary(page);
  const further = await saveBackup(page);
  await openBlank(page);
  await eraseGames(page);
  await openLibrary(page);
  await openBlank(page);
  await seedGames(page, [makePuzzle(1)], [short]);

  const playing = await context.newPage();
  await playing.goto('/?puzzle=puzzle-1&attempt=open-game');
  await expect(playing.locator(`#cell-${cell}`)).toHaveAttribute('data-value', '0');
  await openLibrary(page);
  await chooseFile(page, further);
  await expect(panel(page)).toContainText('1 attempt went further in the backup.');
  await restoreButton(page).click();
  await expect(panel(page)).toContainText('Your backup is restored');

  // The open game is behind now. It must say so instead of saving over the restored moves.
  await playing.bringToFront();
  await playing.locator(`#cell-${cell}`).click();
  await playing.keyboard.press(String(wrong));
  await expect(
    playing.getByRole('region', { name: 'Sudoku game' }).getByRole('alert'),
  ).toContainText('another tab');
  await playing.reload();
  await playing.locator(`#cell-${cell}`).click();
  await playing.keyboard.press(String(wrong));
  await expect(playing.locator(`#cell-${cell}`)).toHaveAttribute('data-value', String(wrong));

  // The device is ahead of the same file now, and stays ahead.
  await page.bringToFront();
  await page.reload();
  await chooseFile(page, further);
  await expect(panel(page)).toContainText('Nothing to restore');
});

test('everything works by keyboard and keeps the reading position', async ({ page }) => {
  await openLibrary(page);
  await page.getByRole('link', { name: 'Restore a backup' }).press('Enter');
  const trigger = panel(page).getByRole('button', { name: 'Restore from a file' });
  // Playwright needs a moment to start listening, and misses a file picker that opens before.
  const choosing = page.waitForEvent('filechooser');
  await trigger.focus();
  await page.keyboard.press('Enter');
  const chooser = await choosing;
  await chooser.setFiles(fixturePath('everyday.sudokubackup'));
  await expect(panel(page).getByText('Restore this backup?')).toBeVisible();
  await expect(panel(page).locator('.kit-backup__outcome')).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(restoreButton(page)).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(panel(page).getByText('Your backup is restored')).toBeVisible();
  await expect(panel(page).locator('.kit-backup__outcome')).toBeFocused();
  await page.keyboard.press('Tab');
  await page.keyboard.press('Enter');
  await expect(panel(page).getByRole('button').first()).toBeFocused();
});

test('backups load only when used, and explain a failed download', async ({ page }) => {
  const requested: string[] = [];
  page.on('request', (request) => requested.push(request.url()));
  await openLibrary(page);
  await page.waitForLoadState('networkidle');
  expect(requested.filter((url) => url.endsWith('.wasm'))).toEqual([]);
  await page.route('**/*.wasm', (route) => route.abort());
  await chooseFile(page, fixturePath('everyday.sudokubackup'));
  await expect(panel(page).getByRole('alert')).toContainText('Check your connection');
  await page.unroute('**/*.wasm');
  await chooseFile(page, fixturePath('everyday.sudokubackup'));
  await expect(restoreButton(page)).toBeVisible();
});

for (const { width, height } of [
  { width: 320, height: 740 },
  { width: 390, height: 844 },
  { width: 844, height: 390 },
])
  test(`the panel fits and stays in view at ${width} by ${height}`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await openLibrary(page);
    await chooseFile(page, fixturePath('conflicts.sudokubackup'));
    await expect(restoreButton(page)).toBeInViewport();
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth),
    ).toBeLessThanOrEqual(0);
  });
