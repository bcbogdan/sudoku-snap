// Renders synthetic Sudoku pages, and pages without a Sudoku, for tests/scan-comparison.mts.
// Drawn by Chromium from seeds, independently of the Rust code that trains the classifier.
//
//   npx tsx tests/synthetic-pages.mts <font directory> <output directory>
//
// Every split gets its own folder, fonts and seeds:
// "check" is for tuning; "test" and "final" are for judging a finished scanner. "test" has
// since led to a change in the training data, so only "final" is still independent.
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { chromium } from '@playwright/test';
import { negativePages } from './synthetic-pages/negatives';
import { pageHtml, type Damage } from './synthetic-pages/page';
import { randomPuzzle, seeded } from './synthetic-pages/random';

const damages: Record<string, Damage> = {
  plain: {},
  'paper-edge': { table: true },
  rotation: { table: true, turn: [6, 18] },
  perspective: { table: true, perspective: true },
  shadow: { shadow: true, perspective: true },
  blur: { blur: [0.9, 1.9], noise: true },
  'low-resolution': { width: 480, blur: [0.2, 0.6], noise: true },
  curved: { table: true, curl: true },
  dark: { dark: true },
  highlighted: { highlights: true },
  'small-on-page': { table: true, small: true, text: true },
  sideways: { table: true, turn: [86, 94] },
  crowded: { table: true, crowded: true },
  faint: { faint: true, noise: true },
  glare: { glare: true, perspective: true },
  tight: { tight: true },
  compressed: { width: 560, quality: 22, turn: [1, 5] },
  combined: {
    table: true,
    perspective: true,
    shadow: true,
    noise: true,
    blur: [0.4, 0.9],
    text: true,
    turn: [2, 8],
  },
};
const pagesPerDamage = 4;

const [fontDirectory, output] = process.argv.slice(2);
if (!fontDirectory || !output)
  throw new Error('Usage: synthetic-pages.mts <font directory> <output directory>');
const fonts = (await readFile('crates/digit-trainer/fonts.tsv', 'utf8'))
  .trim()
  .split('\n')
  .map((line) => line.split('\t'));
const browser = await chromium.launch({ headless: true });
try {
  for (const [splitIndex, split] of ['check', 'test', 'final'].entries()) {
    const files = fonts.filter(([use]) => use === split).map(([, file]) => path.basename(file));
    const folder = path.join(output, split);
    await mkdir(path.join(folder, 'images'), { recursive: true });
    await mkdir(path.join(folder, 'negatives'), { recursive: true });
    const labels: Record<string, object> = {};
    let seed = 1000 * (splitIndex + 1);
    const save = async (file: string, html: string, size: [number, number], quality = 82) => {
      const page = await browser.newPage({ viewport: { width: size[0], height: size[1] } });
      await page.setContent(html);
      await page.evaluate(() => document.fonts.ready);
      await page.screenshot({ path: path.join(folder, file), type: 'jpeg', quality });
      await page.close();
    };
    for (const [kind, damage] of Object.entries(damages))
      for (let index = 0; index < pagesPerDamage; index++) {
        const random = seeded(seed++);
        const font = await readFile(path.join(fontDirectory, files[(seed * 7) % files.length]));
        const puzzle = randomPuzzle(random);
        const { html, width, height } = pageHtml(puzzle, font.toString('base64'), damage, random);
        const file = `images/${kind}-${index + 1}.jpg`;
        await save(file, html, [width, height], damage.quality);
        labels[file] = {
          clues: puzzle.flat().join(''),
          kind,
          clockwiseQuarterTurnsToUpright: kind === 'sideways' ? 3 : 0,
        };
      }
    for (const [name, html] of Object.entries(negativePages(seeded(seed))))
      await save(`negatives/${name}.jpg`, html, [900, 1100]);
    await writeFile(path.join(folder, 'labels.json'), `${JSON.stringify({ labels }, null, 2)}\n`);
    console.log(`Wrote ${Object.keys(labels).length} puzzles to ${folder}`);
  }
} finally {
  await browser.close();
}
