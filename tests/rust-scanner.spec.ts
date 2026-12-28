import { readFile } from 'node:fs/promises';
import path from 'node:path';
import { expect, test, type Page } from '@playwright/test';
import sharp from 'sharp';
import expected from './fixtures/expected.json';
import { fixtureCases } from './scan-comparison-cases';
import { scannerAsset, usesRustScanner } from './support/scanner';

test.skip(!usesRustScanner, 'Covers the Rust scanner build only.');

type Photo = string | { name: string; mimeType: string; buffer: Buffer };
const original = path.resolve('tests/fixtures/original.jpeg');
const jpeg = (buffer: Buffer): Photo => ({ name: 'photo.jpg', mimeType: 'image/jpeg', buffer });

const input = (page: Page) => page.getByLabel('Choose a Sudoku photo', { exact: true });
const choose = (page: Page, photo: Photo) => input(page).setInputFiles(photo);
const inReview = (page: Page) => page.getByRole('button', { name: 'Confirm clues & play' });
const problem = (page: Page) => page.getByRole('main').getByRole('alert');

async function readBoard(page: Page) {
  await expect(inReview(page)).toBeVisible({ timeout: 60_000 });
  return page
    .locator('.cell')
    .evaluateAll((cells) => cells.map((cell) => Number(cell.getAttribute('data-value'))));
}

async function savedPuzzles(page: Page) {
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'My puzzles', exact: true })).toBeVisible();
  return page.locator('.kit-puzzle-card').count();
}

/** The only saved puzzle, with the photo as plain bytes. */
const savedRecord = (page: Page) =>
  page.evaluate(
    () =>
      new Promise<{ fields: string[]; photo: number[]; type: string }>((resolve, reject) => {
        const open = indexedDB.open('sudoku-local');
        open.onerror = () => reject(open.error);
        open.onsuccess = () => {
          const all = open.result.transaction('puzzles').objectStore('puzzles').getAll();
          all.onerror = () => reject(all.error);
          all.onsuccess = async () => {
            const [record] = all.result;
            open.result.close();
            const photo = Array.from(new Uint8Array(await record.image.arrayBuffer()));
            resolve({ fields: Object.keys(record).sort(), photo, type: record.image.type });
          };
        };
      }),
  );

test('the repository’s puzzles are read, with every mistake flagged', async ({ page }) => {
  const puzzles = (await fixtureCases()).filter(
    ({ variant, expected }) => variant === 'identity' && expected,
  );
  expect(puzzles).toHaveLength(5);
  for (const { id, file, expected } of puzzles) {
    await page.goto('/?new');
    await choose(page, file!);
    const board = await readBoard(page);
    const flagged = await page
      .locator('.cell')
      .evaluateAll((cells) => cells.map((cell) => cell.getAttribute('data-unclear') === 'true'));
    const wrong = board.flatMap((value, cell) => (value === expected![cell] ? [] : [cell]));
    expect(
      wrong.filter((cell) => !flagged[cell]),
      `${id}: unflagged mistakes`,
    ).toEqual([]);
    if (id !== 'rozet-rendered') expect(wrong, id).toEqual([]);
  }
});

for (const degrees of [90, 180, 270])
  test(`a photo turned ${degrees} degrees gives upright clues and is saved unchanged`, async ({
    page,
  }) => {
    const photo = await sharp(original).rotate(degrees).jpeg({ quality: 95 }).toBuffer();
    await page.goto('/?new');
    await choose(page, jpeg(photo));
    expect(await readBoard(page)).toEqual(expected);
    const record = await savedRecord(page);
    expect(Buffer.from(record.photo).equals(photo)).toBe(true);
    expect(record.type).toBe('image/jpeg');
    expect(record.fields).toEqual([
      'clues',
      'createdAt',
      'id',
      'image',
      'name',
      'revision',
      'status',
      'uncertain',
      'updatedAt',
    ]);
  });

for (const [orientation, degrees] of [
  [3, 180],
  [6, 270],
  [8, 90],
])
  test(`Exif orientation ${orientation} is applied before scanning`, async ({ page }) => {
    // The clues alone prove nothing: the scanner also reads a sideways or squashed photo.
    const reports: unknown[] = [];
    await page.exposeFunction('report', (value: unknown) => void reports.push(value));
    await page.addInitScript(() => {
      const { report } = window as unknown as { report: (value: unknown) => void };
      const NativeWorker = window.Worker;
      window.Worker = class extends NativeWorker {
        constructor(url: string | URL, options?: WorkerOptions) {
          super(url, options);
          this.addEventListener('message', ({ data }) => {
            if (data.type === 'result') report({ quarterTurns: data.quarterTurns });
          });
        }
        postMessage(message: { width: number; height: number }) {
          if (message.width) report({ width: message.width, height: message.height });
          super.postMessage(message);
        }
      };
    });
    const photo = await sharp(original)
      .rotate(degrees)
      .withMetadata({ orientation })
      .jpeg({ quality: 95 })
      .toBuffer();
    await page.goto('/?new');
    await choose(page, jpeg(photo));
    expect(await readBoard(page)).toEqual(expected);
    expect(reports).toEqual([{ width: 1099, height: 1431 }, { quarterTurns: 0 }]);
  });

for (const [megapixels, width, height] of [
  [12, 3024, 4032],
  [48, 6048, 8064],
])
  test(`a ${megapixels} megapixel photo is read`, async ({ page }) => {
    const photo = await sharp(original)
      .resize(width, height, { fit: 'contain', background: '#ddd' })
      .jpeg({ quality: 90 })
      .toBuffer();
    expect(photo.length).toBeLessThan(20 * 1024 * 1024);
    await page.goto('/?new');
    await choose(page, jpeg(photo));
    expect(await readBoard(page)).toEqual(expected);
  });

test('unusable files are explained in view, and the next photo still works', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 568 });
  const page900 = (text: string) =>
    sharp(
      Buffer.from(
        `<svg xmlns="http://www.w3.org/2000/svg" width="900" height="900"><rect width="900" height="900" fill="white"/><text x="90" y="180" font-size="40">${text}</text></svg>`,
      ),
    );
  const heic = Buffer.concat([
    Buffer.from([0, 0, 0, 24]),
    Buffer.from('ftypheic'),
    Buffer.alloc(64),
  ]);
  const cut = (await readFile(original)).subarray(0, 60);
  const files: [Photo, string][] = [
    [
      jpeg(await page900('Shopping list').jpeg().toBuffer()),
      'Could not find a Sudoku grid. Try a clear photo of the whole board.',
    ],
    [
      jpeg(await page900('').resize(100).jpeg().toBuffer()),
      'This image is too small to read. Choose a larger one.',
    ],
    [
      { name: 'IMG_0001.heic', mimeType: 'image/heic', buffer: heic },
      'This browser cannot open this photo. Choose a JPEG or PNG.',
    ],
    [jpeg(cut), 'This browser cannot open this photo. Choose a JPEG or PNG.'],
    [jpeg(Buffer.alloc(20 * 1024 * 1024 + 1)), 'Please use an image smaller than 20 MB.'],
  ];
  await page.goto('/?new');
  for (const [file, message] of files) {
    await choose(page, file);
    await expect(problem(page)).toContainText(message);
    await expect(problem(page)).toBeInViewport({ ratio: 1 });
    await expect(input(page)).toBeEnabled();
  }
  expect(await savedPuzzles(page)).toBe(0);
  await page.goto('/?new');
  await choose(page, files[0][0]);
  await expect(problem(page)).toBeVisible();
  await choose(page, original);
  expect(await readBoard(page)).toEqual(expected);
  expect(await savedPuzzles(page)).toBe(1);
});

for (const stage of ['Loading', 'Finding', 'Reading the clues'])
  test(`cancelling at "${stage}" stops the worker at once and saves nothing`, async ({ page }) => {
    await page.addInitScript((stage) => {
      const NativeWorker = window.Worker;
      const state = { running: 0, cancelled: false };
      Object.assign(window, { scan: state });
      window.Worker = class extends NativeWorker {
        constructor(url: string | URL, options?: WorkerOptions) {
          super(url, options);
          state.running++;
        }
        terminate() {
          state.running--;
          super.terminate();
        }
      };
      // A scan is over sooner than a test can click, so click from within the page.
      new MutationObserver(() => {
        const status = document.querySelector('main [role=status]')?.textContent;
        const cancel = Array.from(document.querySelectorAll('button')).find(
          (button) => button.textContent === 'Cancel reading',
        );
        if (state.cancelled || !cancel || !status?.startsWith(stage)) return;
        state.cancelled = true;
        cancel.click();
      }).observe(document, { subtree: true, childList: true, characterData: true });
    }, stage);
    await page.goto('/?new');
    await choose(page, original);
    await expect(page.getByRole('main').getByRole('status')).toContainText(
      'Photo processing cancelled.',
    );
    await expect(input(page)).toBeEnabled();
    const state = () =>
      page.evaluate(
        () => (window as unknown as { scan: { running: number; cancelled: boolean } }).scan,
      );
    expect(await state()).toEqual({ running: 0, cancelled: true });
    // Longer than a whole scan, had it gone on.
    await page.waitForTimeout(1500);
    await expect(page).toHaveURL(/\?new$/);
    expect(await savedPuzzles(page)).toBe(0);
  });

test('a failed scanner download is explained, and the next try downloads it again', async ({
  page,
}) => {
  await page.setViewportSize({ width: 320, height: 568 });
  let failures = 0;
  await page.route(scannerAsset, (route) => {
    failures++;
    return failures === 1 ? route.abort() : route.fulfill({ status: 503 });
  });
  await page.goto('/?new');
  for (const attempt of [1, 2]) {
    await choose(page, original);
    await expect.poll(() => failures).toBe(attempt);
    await expect(input(page)).toBeEnabled();
    await expect(problem(page)).toContainText(
      'Could not load the photo reader. Check your connection and try again',
    );
    await expect(problem(page)).toBeInViewport({ ratio: 1 });
  }
  await page.unroute(scannerAsset);
  await choose(page, original);
  expect(await readBoard(page)).toEqual(expected);
  expect(await savedPuzzles(page)).toBe(1);
});
