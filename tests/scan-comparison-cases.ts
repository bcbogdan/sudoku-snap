import { readFile, readdir } from 'node:fs/promises';
import path from 'node:path';
import { parseRows } from './ocr-evaluation-metrics';

export interface ScanCase {
  id: string;
  group: string;
  /** Absent for drawn negatives. */
  file?: string;
  variant: 'identity' | 'rotate-2' | 'blur-1' | 'blank' | 'text-only';
  /** Null when a scanner must refuse the image. */
  expected: number[] | null;
  /** Clockwise turns that put the digits upright. */
  quarterTurns?: number;
}

const fixtures = path.resolve('tests/fixtures');

/** The same thirteen cases as tests/ocr-evaluation.mts. */
export async function fixtureCases(): Promise<ScanCase[]> {
  const read = async (file: string) =>
    JSON.parse(await readFile(path.join(fixtures, file), 'utf8'));
  const manifest: { id: string; file: string; rows: string[] }[] = await read(
    'ocr-evaluation/manifest.json',
  );
  return [
    ...(await Promise.all(
      [
        ['original', 'expected.json'],
        ['dark-highlighted', 'dark-highlighted.json'],
      ].map(async ([id, labels]) => ({
        id,
        group: 'fixture',
        file: path.join(fixtures, `${id}.jpeg`),
        variant: 'identity' as const,
        expected: (await read(labels)) as number[],
      })),
    )),
    ...manifest.flatMap(({ id, file, rows }) =>
      (['identity', 'rotate-2', 'blur-1'] as const).map((variant) => ({
        id: variant === 'identity' ? id : `${id}/${variant}`,
        group: 'fixture',
        file: path.join(fixtures, 'ocr-evaluation', file),
        variant,
        expected: parseRows(rows),
      })),
    ),
    ...(['blank', 'text-only'] as const).map((variant) => ({
      id: variant,
      group: 'fixture',
      variant,
      expected: null,
    })),
  ];
}

interface Label {
  /** 81 digits, row by row with the digits upright, 0 for an empty cell. */
  clues: string;
  kind?: string;
  /** After the Exif orientation has been applied. */
  clockwiseQuarterTurnsToUpright?: number;
}

const isImage = (file: string) => /\.(jpe?g|png|webp)$/i.test(file);

/** Names a photo without the suffix of its reduced or cropped copies. */
const photoName = (file: string) => file.replace(/-(\d+px|crop)(?=\.\w+$)/, '');

/**
 * Photos listed in a labels file, `{ "labels": { "<path>": Label } }` with paths relative to
 * that file, and optionally a folder of images without a 9x9 Sudoku. Copies of a photo named
 * `-2000px` or `-crop` are left out, so that every photo counts once.
 */
export async function photoCases(labelsFile: string, negatives?: string): Promise<ScanCase[]> {
  const folder = path.dirname(path.resolve(labelsFile));
  const { labels }: { labels: Record<string, Label> } = JSON.parse(
    await readFile(labelsFile, 'utf8'),
  );
  const puzzles = Object.entries(labels)
    .filter(([file]) => photoName(file) === file || !(photoName(file) in labels))
    .map(([file, label]): ScanCase => {
      if (!/^\d{81}$/.test(label.clues)) throw new Error(`${file} needs a label of 81 digits.`);
      return {
        id: path.parse(file).name,
        group: label.kind ?? 'puzzle',
        file: path.join(folder, file),
        variant: 'identity',
        expected: Array.from(label.clues, Number),
        quarterTurns: label.clockwiseQuarterTurnsToUpright ?? 0,
      };
    });
  if (!negatives) return puzzles;
  const names = (await readdir(negatives)).filter(isImage).sort();
  return [
    ...puzzles,
    ...names
      .filter((name) => photoName(name) === name || !names.includes(photoName(name)))
      .map((name): ScanCase => ({
        id: path.parse(name).name,
        group: 'no sudoku',
        file: path.resolve(negatives, name),
        variant: 'identity',
        expected: null,
      })),
  ];
}
