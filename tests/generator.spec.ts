import { expect, test, type Page } from '@playwright/test';
import { solve } from '../lib/sudoku';

const level = (page: Page, name: string) => page.getByRole('radio', { name, exact: true });
const make = (page: Page) => page.getByRole('button', { name: 'Make a puzzle' });
const inPlay = (page: Page) => page.getByRole('button', { name: 'Undo move' });

async function savedPuzzles(page: Page) {
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'My puzzles', exact: true })).toBeVisible();
  return page.locator('.kit-puzzle-card').count();
}

/** Holds the engine download, so that making a puzzle lasts until it is released. */
async function holdEngine(page: Page) {
  let release = () => {};
  const released = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route('**/*.wasm', async (route) => {
    await released;
    // Cancelling stops the worker that asked for this file.
    await route.continue().catch(() => {});
  });
  return release;
}

for (const name of ['Easy', 'Medium', 'Hard', 'Expert'])
  test(`choosing ${name} opens a playable game without a clue review`, async ({ page }) => {
    await page.goto('/?new');
    // The radio covers its own label, so a pointer reaches it wherever it lands.
    await level(page, name).click();
    await make(page).click();
    await expect(inPlay(page)).toBeVisible();
    await expect(page.getByRole('heading', { level: 1 })).toContainText(`${name} · `);
    const clues = await page
      .locator('.cell')
      .evaluateAll((cells) => cells.map((cell) => Number(cell.getAttribute('data-value'))));
    const { count, solution } = solve(clues);
    expect(count).toBe(1);
    const empty = clues.indexOf(0);
    const cell = page.locator(`#cell-${empty}`);
    await cell.press(String(solution![empty]));
    await expect(cell).toHaveAttribute('data-value', String(solution![empty]));
    await expect(cell).not.toHaveAttribute('data-wrong', 'true');
    await page.reload();
    await expect(cell).toHaveAttribute('data-value', String(solution![empty]));
    expect(await savedPuzzles(page)).toBe(1);
  });

test('a puzzle can be made and cancelled with only the keyboard', async ({ page }) => {
  await page.goto('/?new');
  const release = await holdEngine(page);
  await page.getByRole('button', { name: 'Enter clues by hand' }).focus();
  await page.keyboard.press('Tab');
  await expect(level(page, 'Easy')).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await expect(level(page, 'Hard')).toBeChecked();
  await page.keyboard.press('Tab');
  await expect(make(page)).toBeFocused();
  await page.keyboard.press('Enter');
  const status = page.getByRole('main').getByRole('status');
  await expect(status).toHaveText('Making your puzzle. Level: Hard…');
  await expect(status).toBeInViewport({ ratio: 1 });
  await expect(make(page)).toBeFocused();
  await page.keyboard.press('Tab');
  await page.keyboard.press('Enter');
  await expect(status).toHaveText('Cancelled. No puzzle was saved.');
  await expect(make(page)).toBeFocused();
  await expect(level(page, 'Hard')).toBeChecked();
  release();
  await page.keyboard.press('Enter');
  await expect(inPlay(page)).toBeVisible();
  expect(await savedPuzzles(page)).toBe(1);
});

test('cancelling saves nothing, and photos can be added again', async ({ page }) => {
  await page.goto('/?new');
  const release = await holdEngine(page);
  await make(page).click();
  const photo = page.getByLabel('Choose a Sudoku photo', { exact: true });
  await expect(photo).toBeDisabled();
  await page.getByRole('button', { name: 'Cancel', exact: true }).click();
  await expect(photo).toBeEnabled();
  await expect(page.getByRole('button', { name: 'Enter clues by hand' })).toBeEnabled();
  release();
  expect(await savedPuzzles(page)).toBe(0);
});

test('a failed engine download is explained in view, and the next try works', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 568 });
  await page.route('**/*.wasm', (route) => route.abort());
  await page.goto('/?new');
  await make(page).click();
  const error = page.getByRole('main').getByRole('alert');
  await expect(error).toContainText('Could not load the game. Check your connection');
  await expect(error).toBeInViewport({ ratio: 1 });
  await expect(make(page)).toBeFocused();
  expect(await savedPuzzles(page)).toBe(0);
  await page.goto('/?new');
  await make(page).click();
  await expect(error).toBeVisible();
  await page.unroute('**/*.wasm');
  await make(page).click();
  await expect(inPlay(page)).toBeVisible();
  expect(await savedPuzzles(page)).toBe(1);
});

test('double-clicking during a slow navigation makes one puzzle', async ({ page }) => {
  await page.goto('/?new');
  await page.route('**/?puzzle=*', async (route) => {
    await new Promise((resolve) => setTimeout(resolve, 1500));
    await route.continue();
  });
  // Playwright's own click would wait for the navigation, hiding the gap being tested.
  await make(page).evaluate((button: HTMLButtonElement) => {
    button.click();
    button.click();
    setTimeout(() => button.click(), 700);
  });
  await expect(inPlay(page)).toBeVisible();
  expect(await savedPuzzles(page)).toBe(1);
});

for (const colorScheme of ['light', 'dark'] as const)
  for (const [width, height] of [
    [320, 568],
    [390, 844],
    [844, 390],
    [1280, 900],
  ])
    test(`the level picker fits ${width}x${height} in ${colorScheme}`, async ({
      page,
    }, testInfo) => {
      await page.setViewportSize({ width, height });
      await page.emulateMedia({ colorScheme, reducedMotion: 'reduce' });
      await page.goto('/?new');
      await level(page, 'Expert').click();
      const capture = async (name: string, fullPage: boolean) =>
        page.screenshot({
          path: testInfo.outputPath(`${name}-${width}x${height}-${colorScheme}.png`),
          fullPage,
        });
      await capture('new-puzzle', true);
      for (const target of await page.locator('.kit-difficulty__level').all()) {
        const box = (await target.boundingBox())!;
        expect(box.height).toBeGreaterThanOrEqual(44);
        expect(box.x + box.width).toBeLessThanOrEqual(width);
      }
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(
        true,
      );
      const release = await holdEngine(page);
      await make(page).click();
      await expect(page.getByRole('main').getByRole('status')).toBeInViewport({ ratio: 1 });
      await expect(page.getByRole('button', { name: 'Cancel', exact: true })).toBeInViewport({
        ratio: 1,
      });
      await capture('making', false);
      release();
      await expect(inPlay(page)).toBeVisible();
      await capture('playing', false);
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(
        true,
      );
    });
