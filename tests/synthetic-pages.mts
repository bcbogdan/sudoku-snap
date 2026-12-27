// Renders synthetic Sudoku pages, and pages without a Sudoku, for tests/scan-comparison.mts.
// Drawn by Chromium from seeds, independently of the Rust code that trains the classifier.
//
//   npx tsx tests/synthetic-pages.mts <font directory> <output directory>
//
// The output is a manifest with three splits, each drawn in its own fonts from its own seeds:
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
await mkdir(output, { recursive: true });
const fonts = (await readFile('crates/digit-trainer/fonts.tsv', 'utf8'))
  .trim()
  .split('\n')
  .map((line) => line.split('\t'));
const manifest: object[] = [];
const labels: Record<string, string[] | null> = {};
const browser = await chromium.launch({ headless: true });
try {
  for (const [splitIndex, split] of ['check', 'test', 'final'].entries()) {
    const files = fonts.filter(([use]) => use === split).map(([, file]) => path.basename(file));
    let seed = 1000 * (splitIndex + 1);
    const save = async (
      id: string,
      group: string,
      html: string,
      width: number,
      height: number,
      quality = 82,
    ) => {
      const page = await browser.newPage({ viewport: { width, height } });
      await page.setContent(html);
      await page.evaluate(() => document.fonts.ready);
      const file = `${id}.jpg`;
      await page.screenshot({ path: path.join(output, file), type: 'jpeg', quality });
      await page.close();
      manifest.push({ id, file, split, group });
    };
    for (const [group, damage] of Object.entries(damages))
      for (let index = 0; index < pagesPerDamage; index++) {
        const random = seeded(seed++);
        const file = files[(seed * 7) % files.length];
        const font = (await readFile(path.join(fontDirectory, file))).toString('base64');
        const puzzle = randomPuzzle(random);
        const id = `${split}-${group}-${index + 1}`;
        const { html, width, height } = pageHtml(puzzle, font, damage, random);
        await save(id, group, html, width, height, damage.quality);
        labels[id] = puzzle.map((row) => row.join(''));
      }
    for (const [name, html] of Object.entries(negativePages(seeded(seed)))) {
      const id = `${split}-no-${name}`;
      await save(id, 'negative', html, 900, 1100);
      labels[id] = null;
    }
  }
} finally {
  await browser.close();
}
await writeFile(path.join(output, 'manifest.json'), `${JSON.stringify(manifest, null, 2)}\n`);
await writeFile(path.join(output, 'labels.json'), `${JSON.stringify(labels, null, 2)}\n`);
console.log(`Wrote ${manifest.length} pages to ${output}`);
