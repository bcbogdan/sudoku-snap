// Compares the browser scanner with crates/sudoku-scan on identical pixels, cell by cell.
// Accuracy is reported, not asserted. Images and results stay on this machine.
//
// The repository's fixtures:
//   npx tsx tests/scan-comparison.mts [--report report.json]
// Any folder of photos, in the format described in scan-comparison-cases.ts:
//   npx tsx tests/scan-comparison.mts --labels photos/labels.json --negatives photos/negatives \
//     --report report.json
//
// --upright turns sideways photos first, --only-new skips the slower browser scanner.
// --web adds the Rust scanner as the web app runs it: the untouched file is decoded, reduced and
// read by the browser. Its table column shows the first scan, the report also a second one.
import { execFileSync } from 'node:child_process';
import { mkdtemp, readFile, readdir, rm, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { chromium, type Browser } from '@playwright/test';
import { scoreBoard } from './ocr-evaluation-metrics';
import { fixtureCases, photoCases, type ScanCase } from './scan-comparison-cases';
import { failedDownload, failedScan, unreadableFile } from '../lib/photo-scan-messages';
import { serveReader } from './support/browser-reader';

interface Scan {
  board: number[] | null;
  uncertain: number[];
  error: string | null;
  milliseconds: number;
  addedKilobytes: number | null;
  quarterTurns?: number;
  confidence?: number[];
  /** The same photo again, once the browser has the scanner's files. */
  laterMilliseconds?: number;
}

const { values: options } = parseArgs({
  options: {
    labels: { type: 'string' },
    negatives: { type: 'string' },
    report: { type: 'string' },
    upright: { type: 'boolean' },
    'only-new': { type: 'boolean' },
    web: { type: 'boolean' },
  },
});
if (options.negatives && !options.labels) throw new Error('--negatives needs --labels.');
const cases = options.labels
  ? await photoCases(options.labels, options.negatives)
  : await fixtureCases();

execFileSync(
  'cargo',
  ['build', '--release', '--locked', '-p', 'sudoku-scan', '--example', 'scan'],
  { stdio: 'inherit' },
);
const temporary = await mkdtemp(
  path.join(process.env.OCR_EVALUATION_TEMP_DIR ?? '/tmp/opencode', 'scan-comparison-'),
);
const port = Number(process.env.OCR_EVALUATION_PORT ?? 3193);
const reader = await serveReader(port);
const webReader = options.web ? await serveReader(port + 1, 'rust') : null;
const browser = await chromium.launch({ headless: true });
const results: (ScanCase & { current: Scan | null; next: Scan; web: Scan | null })[] = [];
try {
  for (const item of cases) {
    const pixels = path.join(temporary, 'pixels.png');
    await writeFile(pixels, await decode(browser, item));
    const [line] = execFileSync('target/release/examples/scan', [pixels], { encoding: 'utf8' })
      .trim()
      .split('\n');
    const next: Scan = JSON.parse(line);
    const current = options['only-new'] ? null : await scanInBrowser(browser, reader.url, pixels);
    // Only drawn or altered cases have no file of their own to open.
    const untouched = item.variant === 'identity' && !(options.upright && item.quarterTurns);
    const photo = untouched && item.file ? item.file : pixels;
    const web = webReader && (await scanInBrowser(browser, webReader.url, photo, 2));
    // Otherwise a scanner that never ran would pass for one that refused the image.
    if (web?.error && [failedDownload, failedScan, unreadableFile].includes(web.error))
      throw new Error(`${item.id}: ${web.error}`);
    results.push({ ...item, current, next, web });
    console.error(`${results.length}/${cases.length} ${item.id}`);
  }
} finally {
  await browser.close();
  await reader.close();
  await webReader?.close();
  await rm(temporary, { recursive: true, force: true });
}

printTable();
if (options.report)
  await writeFile(
    options.report,
    `${JSON.stringify(
      {
        commit: execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim(),
        measuredAt: new Date().toISOString(),
        upright: Boolean(options.upright),
        photos: results.map(({ file, current, next, web, ...item }) => ({
          ...item,
          current: current && { ...current, score: summarize(item.expected, current) },
          new: { ...next, score: summarize(item.expected, next) },
          web: web && { ...web, score: summarize(item.expected, web) },
        })),
      },
      null,
      2,
    )}\n`,
  );

/** The case as a PNG, so that both scanners start from the same decoded pixels. */
async function decode(browser: Browser, item: ScanCase): Promise<Buffer> {
  const page = await browser.newPage();
  try {
    await page.goto(reader.url);
    const source = item.file ? (await readFile(item.file)).toString('base64') : null;
    const png = await page.evaluate(
      async ({ source, variant, turns }) => {
        const bytes = source && Uint8Array.from(atob(source), (c) => c.charCodeAt(0));
        const bitmap = bytes ? await createImageBitmap(new Blob([bytes])) : null;
        const size = [bitmap?.width ?? 900, bitmap?.height ?? 900];
        if (turns % 2) size.reverse();
        const canvas = new OffscreenCanvas(size[0], size[1]);
        const context = canvas.getContext('2d')!;
        context.fillStyle = 'white';
        context.fillRect(0, 0, canvas.width, canvas.height);
        if (bitmap) {
          context.translate(canvas.width / 2, canvas.height / 2);
          context.rotate((turns * Math.PI) / 2);
          if (variant === 'rotate-2') context.rotate((2 * Math.PI) / 180);
          if (variant === 'blur-1') context.filter = 'blur(1px)';
          context.drawImage(bitmap, -bitmap.width / 2, -bitmap.height / 2);
        } else if (variant === 'text-only') {
          context.fillStyle = 'black';
          context.font = '40px sans-serif';
          context.fillText('Shopping list', 90, 180);
          context.fillText('1 apple, 2 oranges, 3 pears', 90, 270);
        }
        const blob = await canvas.convertToBlob({ type: 'image/png' });
        const url = await new Promise<string>((resolve, reject) => {
          const file = new FileReader();
          file.onload = () => resolve(file.result as string);
          file.onerror = () => reject(file.error);
          file.readAsDataURL(blob);
        });
        return url.slice(url.indexOf(',') + 1);
      },
      { source, variant: item.variant, turns: options.upright ? (item.quarterTurns ?? 0) : 0 },
    );
    return Buffer.from(png, 'base64');
  } finally {
    await page.close();
  }
}

async function scanInBrowser(
  browser: Browser,
  url: string,
  photo: string,
  repeats = 1,
): Promise<Scan> {
  const context = await browser.newContext();
  try {
    await context.addInitScript('window.__name = (value) => value');
    const page = await context.newPage();
    await page.goto(url);
    const image = (await readFile(photo)).toString('base64');
    await page.evaluate((image) => {
      const bytes = Uint8Array.from(atob(image), (c) => c.charCodeAt(0));
      // Browsers recognise images by their content.
      Object.assign(window, { photo: new File([bytes], 'photo', { type: 'image/png' }) });
    }, image);
    const before = await browserMemory();
    let peak = before;
    let running = true;
    const sampling = (async () => {
      while (running) {
        const now = await browserMemory();
        if (now !== null && peak !== null) peak = Math.max(peak, now);
        await new Promise((resolve) => setTimeout(resolve, 30));
      }
    })();
    const result = await page.evaluate(async (repeats) => {
      const entry = '/reader.js';
      const { readSudoku } = await import(/* @vite-ignore */ entry);
      const { photo } = window as unknown as { photo: File };
      const read = async (): Promise<Omit<Scan, 'addedKilobytes'>> => {
        const started = performance.now();
        try {
          const { board, uncertain, quarterTurns } = await readSudoku(photo, () => {});
          const milliseconds = performance.now() - started;
          return { board, uncertain, quarterTurns, error: null, milliseconds };
        } catch (error) {
          const message = error instanceof Error ? error.message : String(error);
          const milliseconds = performance.now() - started;
          return { board: null, uncertain: [], error: message, milliseconds };
        }
      };
      const first = await read();
      for (let again = 1; again < repeats; again++)
        first.laterMilliseconds = (await read()).milliseconds;
      return first;
    }, repeats);
    running = false;
    await sampling;
    return {
      ...result,
      addedKilobytes: peak === null || before === null ? null : peak - before,
    };
  } finally {
    await context.close();
  }
}

/** Proportional memory of every process this script started; null outside Linux. */
async function browserMemory(): Promise<number | null> {
  try {
    const parents = new Map<number, number>();
    for (const name of await readdir('/proc')) {
      if (!/^\d+$/.test(name)) continue;
      const status = await readFile(`/proc/${name}/stat`, 'utf8').catch(() => '');
      const parent = /\) \S (\d+)/.exec(status)?.[1];
      if (parent) parents.set(Number(name), Number(parent));
    }
    const ours = (id: number | undefined): boolean =>
      id !== undefined && (parents.get(id) === process.pid || ours(parents.get(id)));
    let total = 0;
    for (const id of parents.keys()) {
      if (!ours(id)) continue;
      const usage = await readFile(`/proc/${id}/smaps_rollup`, 'utf8').catch(() => '');
      total += Number(/^Pss:\s+(\d+)/m.exec(usage)?.[1] ?? 0);
    }
    return total;
  } catch {
    return null;
  }
}

interface Summary {
  /** For images a scanner must refuse; null for puzzles. */
  rejected: boolean | null;
  /** Null when no board was read. */
  exact: number | null;
  missed: number;
  silentlyMissed: number;
  wrong: number;
  silentlyWrong: number;
  flagged: number;
}

function summarize(expected: number[] | null, scan: Scan): Summary {
  const nothing = { missed: 0, silentlyMissed: 0, wrong: 0, silentlyWrong: 0, flagged: 0 };
  if (!expected) return { ...nothing, rejected: scan.board === null, exact: null };
  if (!scan.board) return { ...nothing, rejected: null, exact: null };
  const score = scoreBoard(expected, scan.board, scan.uncertain);
  const wrong = score.mismatches.filter(({ actual }) => actual !== 0);
  const missed = score.mismatches.filter(({ actual }) => actual === 0);
  return {
    rejected: null,
    exact: score.exactCells,
    missed: missed.length,
    silentlyMissed: missed.filter(({ flagged }) => !flagged).length,
    wrong: wrong.length,
    silentlyWrong: wrong.filter(({ flagged }) => !flagged).length,
    flagged: scan.uncertain.length,
  };
}

/** What a player would see differently: digits, flags, or whether there is a board at all. */
function differencesBetween(native: Scan, web: Scan): string[] {
  if (!native.board || !web.board)
    return Boolean(native.board) === Boolean(web.board)
      ? []
      : [`new ${native.error ?? 'read it'}, web ${web.error ?? 'read it'}`];
  const nativeBoard = native.board;
  return web.board.flatMap((digit, cell) => {
    const flags = [native, web].map(({ uncertain }) => uncertain.includes(cell));
    return digit === nativeBoard[cell] && flags[0] === flags[1]
      ? []
      : [
          `cell ${cell} new ${nativeBoard[cell]}${flags[0] ? '?' : ''}` +
            ` web ${digit}${flags[1] ? '?' : ''}`,
        ];
  });
}

function printTable() {
  const cell = (expected: number[] | null, scan: Scan | null) => {
    if (!scan) return ['', '', '', '', ''];
    const summary = summarize(expected, scan);
    const outcome =
      summary.rejected !== null
        ? [summary.rejected ? 'rejected' : 'NOT REJECTED', '', '', '']
        : summary.exact === null
          ? ['no reading', '', '', '']
          : [
              `${summary.exact}/81`,
              `${summary.missed} (${summary.silentlyMissed})`,
              `${summary.wrong} (${summary.silentlyWrong})`,
              `${summary.flagged}`,
            ];
    const memory = scan.addedKilobytes === null ? '?' : (scan.addedKilobytes / 1024).toFixed(0);
    return [...outcome, `${scan.milliseconds.toFixed(0)} ms, ${memory} MB`];
  };
  const headings = ['exact', 'missed', 'wrong', 'flagged', 'cost'];
  const rows = [
    [
      'case',
      ...headings.map((name) => `current ${name}`),
      ...headings.map((name) => `new ${name}`),
      ...(options.web ? headings.map((name) => `web ${name}`) : []),
    ],
    ...results.map(({ id, expected, current, next, web }) => [
      id,
      ...cell(expected, current),
      ...cell(expected, next),
      ...(options.web ? cell(expected, web) : []),
    ]),
  ];
  rows.splice(
    1,
    0,
    rows[0].map(() => '---'),
  );
  console.log('Missed clues and wrong digits: total (not flagged uncertain).\n');
  for (const row of rows) console.log(`| ${row.join(' | ')} |`);

  if (options.web) {
    const changed = results.flatMap(({ id, next, web }) => {
      const differences = web ? differencesBetween(next, web) : [];
      return differences.length ? [`${id}: ${differences.join('; ')}`] : [];
    });
    console.log(`\n${changed.length} of ${results.length} differ between new and web.`);
    for (const line of changed) console.log(line);
  }

  console.log('');
  for (const group of [...new Set(results.map(({ group }) => group)), 'all'])
    for (const scanner of ['current', 'next', 'web'] as const) {
      const scans = results
        .filter((result) => group === 'all' || result.group === group)
        .flatMap(({ expected, [scanner]: scan }) => (scan ? [summarize(expected, scan)] : []));
      if (!scans.length) continue;
      const sum = (name: 'missed' | 'silentlyMissed' | 'wrong' | 'silentlyWrong' | 'flagged') =>
        scans.reduce((total, scan) => total + scan[name], 0);
      const boards = scans.filter((scan) => scan.rejected === null);
      const negatives = scans.filter((scan) => scan.rejected !== null);
      console.log(
        `${group}, ${scanner === 'next' ? 'new' : scanner}: ` +
          `${boards.filter((scan) => scan.exact === 81).length}/${boards.length} boards perfect, ` +
          `${boards.filter((scan) => scan.exact === null).length} not read, ` +
          `${sum('missed')} (${sum('silentlyMissed')}) missed, ` +
          `${sum('wrong')} (${sum('silentlyWrong')}) wrong, ${sum('flagged')} flagged, ` +
          `${negatives.filter((scan) => scan.rejected).length}/${negatives.length} negatives rejected`,
      );
    }
}
