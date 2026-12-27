import { expect, test } from '@playwright/test';
import sharp from 'sharp';
import { puzzleShareURL } from '../lib/sharing';
import { designURL, screenIds, seedDesignScreens } from './design-screen-fixtures';
import clues from './fixtures/expected.json';

const rustEngine = process.env.NEXT_PUBLIC_SUDOKU_ENGINE !== 'typescript';

for (const width of [2600, 4000])
  test(`a grid that is small in a ${width}px photo is read, not the page around it`, async ({
    page,
  }) => {
    const photo = await sharp({
      create: { width, height: Math.round(width * 1.23), channels: 3, background: '#8a7f70' },
    })
      .composite([{ input: 'tests/fixtures/original.jpeg' }])
      .jpeg({ quality: 90 })
      .toBuffer();
    await page.goto('/?new');
    await page
      .getByLabel('Choose a Sudoku photo', { exact: true })
      .setInputFiles({ name: 'page.jpg', mimeType: 'image/jpeg', buffer: photo });
    await expect(page.getByRole('button', { name: 'Confirm clues & play' })).toBeVisible({
      timeout: 120_000,
    });
    expect(
      await page
        .locator('.cell')
        .evaluateAll((cells) => cells.map((cell) => Number(cell.getAttribute('data-value')))),
    ).toEqual(clues);
  });

test('typing reaches the selected square on load and after Undo', async ({ page, baseURL }) => {
  await page.goto(puzzleShareURL(baseURL!, clues, 'Typing'));
  await page.getByRole('button', { name: 'Confirm clues & play' }).click();
  const undo = page.getByRole('button', { name: 'Undo move' });
  await expect(undo).toBeVisible();
  const first = page.locator('#cell-0');
  await page.keyboard.press('8');
  await expect(first).toHaveAttribute('data-value', '8');
  await page.keyboard.press('ArrowRight');
  await expect(page.locator('#cell-1')).toBeFocused();
  await page.keyboard.press('6');
  await expect(page.locator('#cell-1')).toHaveAttribute('data-value', '6');
  await undo.click();
  await expect(page.locator('#cell-1')).toHaveAttribute('data-value', '0');
  await expect(undo).toBeFocused();
  await page.keyboard.press('4');
  await expect(page.locator('#cell-1')).toHaveAttribute('data-value', '4');
  await page.getByRole('button', { name: 'Rename puzzle' }).click();
  await page.keyboard.press('7');
  await expect(page.locator('#cell-1')).toHaveAttribute('data-value', '4');
});

test('stepping to either end of the replay keeps keyboard focus in its controls', async ({
  page,
}) => {
  await seedDesignScreens(page);
  await page.goto(designURL(screenIds.mixed, screenIds.active));
  await page.getByRole('button', { name: 'Move history', exact: true }).click();
  await page.getByRole('button', { name: 'First move', exact: true }).press('Enter');
  await expect(page.getByRole('slider', { name: 'Attempt history' })).toBeFocused();
});

test('board and keypad are visible together on a phone held sideways', async ({ page }) => {
  await page.setViewportSize({ width: 844, height: 390 });
  await seedDesignScreens(page);
  await page.goto(designURL(screenIds.mixed, screenIds.active));
  const board = page.getByRole('group', { name: 'Sudoku board' });
  await board.scrollIntoViewIfNeeded();
  await expect(board).toBeInViewport({ ratio: 0.99 });
  await expect(page.getByRole('button', { name: /^Enter 9/ })).toBeInViewport({ ratio: 0.99 });
});

test('an invalid shared link offers a way out instead of reopening itself', async ({ page }) => {
  await page.goto('/?p=1.not-a-puzzle!');
  await page.getByRole('link', { name: 'Go to My puzzles' }).click();
  await expect(page.getByRole('heading', { name: 'My puzzles', exact: true })).toBeVisible();
});

test('double-clicking a create action during a slow navigation makes one draft', async ({
  page,
}) => {
  await page.goto('/?new');
  await page.route('**/?puzzle=*', async (route) => {
    await new Promise((resolve) => setTimeout(resolve, 1000));
    await route.continue();
  });
  // Playwright's own click would wait for the navigation, hiding the gap being tested.
  await page.getByRole('button', { name: 'Enter clues by hand' }).evaluate((button) => {
    (button as HTMLButtonElement).click();
    setTimeout(() => (button as HTMLButtonElement).click(), 300);
  });
  await expect(page.getByRole('button', { name: 'Confirm clues & play' })).toBeVisible();
  await page.goto('/');
  await expect(page.locator('.kit-puzzle-card')).toHaveCount(1);
});

test.describe('engine download failures', () => {
  test.skip(!rustEngine, 'Nothing to download.');

  test('a failed new attempt is explained where the player is looking', async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await seedDesignScreens(page);
    await page.route('**/*.wasm', (route) => route.abort());
    await page.goto(designURL(screenIds.mixed));
    await page.getByRole('button', { name: 'New attempt' }).click();
    const error = page.getByRole('main').getByRole('alert');
    await expect(error).toContainText('Could not load the game.');
    await expect(error).toBeInViewport({ ratio: 1 });
    await expect(error).toBeFocused();
  });

  test('mistakes are highlighted again once the engine loads', async ({ page, baseURL }) => {
    await page.goto(puzzleShareURL(baseURL!, clues, 'Recovered engine'));
    await page.getByRole('button', { name: 'Confirm clues & play' }).click();
    await expect(page.getByRole('button', { name: 'Undo move' })).toBeVisible();
    await page.route('**/*.wasm', (route) => route.abort());
    await page.reload();
    await expect(page.getByText('Could not load the game.')).toBeVisible();
    await page.unroute('**/*.wasm');
    await page.locator('#cell-0').click();
    await page.keyboard.press('1');
    await expect(page.locator('#cell-0')).toHaveAttribute('data-wrong', 'true');
  });
});
