import { readFile } from 'node:fs/promises';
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

type Entry = Record<string, unknown>;

const text = (entry: Entry, ...names: string[]) => {
  const name = names.find((name) => typeof entry[name] === 'string');
  return name === undefined ? undefined : (entry[name] as string);
};

/**
 * Reads a folder of images described by a manifest and a labels file.
 *
 * Manifest: an array, `{ "images": [...] }`, or an object keyed by ID. An entry is a file
 * name or `{ id?, file, split?, group? }`. Labels: an array of `{ id | file, ... }`, or an
 * object keyed by ID or file name. A label is nine strings of nine digits, one 81-digit
 * string, or 81 numbers, 0 meaning empty; or null when the image must be refused. It may be
 * wrapped as `{ "rows" | "digits" | "board" | "cells" | "expected": ... }`.
 */
export async function folderCases(
  manifestFile: string,
  labelsFile: string,
  split?: string,
): Promise<ScanCase[]> {
  const folder = path.dirname(path.resolve(manifestFile));
  const manifest = JSON.parse(await readFile(manifestFile, 'utf8'));
  const entries = listed(manifest).map(([key, value]): Entry =>
    typeof value === 'string' ? { file: value } : { id: key, ...(value as Entry) },
  );
  const splits = [...new Set(entries.map((entry) => entry.split).filter(Boolean))];
  // A held-out split must never be opened by accident.
  if (splits.length > 1 && !split)
    throw new Error(`Choose one split with --split: ${splits.join(', ')}.`);
  if (split && !splits.includes(split)) throw new Error(`The manifest has no "${split}" split.`);

  const labels = new Map<string, unknown>();
  for (const [key, value] of listed(JSON.parse(await readFile(labelsFile, 'utf8')))) {
    const entry = value as Entry | null;
    const name = key ?? text(entry ?? {}, 'id', 'file', 'filename', 'path');
    if (name !== undefined) labels.set(name, value);
  }
  return entries
    .filter((entry) => !split || entry.split === split)
    .map((entry) => {
      const file = text(entry, 'file', 'filename', 'path');
      if (!file) throw new Error(`Manifest entry without a file: ${JSON.stringify(entry)}`);
      const id = text(entry, 'id') ?? file;
      const key = [id, file, path.basename(file)].find((key) => labels.has(key));
      if (key === undefined) throw new Error(`No label for ${id}.`);
      return {
        id,
        group: text(entry, 'group', 'category') ?? 'external',
        file: path.resolve(folder, file),
        variant: 'identity',
        expected: parseLabel(labels.get(key), id),
      };
    });
}

function listed(value: unknown): [string | undefined, unknown][] {
  if (Array.isArray(value)) return value.map((item) => [undefined, item]);
  const { images, labels } = value as Entry;
  const inner = images ?? labels;
  return inner ? listed(inner) : Object.entries(value as Entry);
}

function parseLabel(label: unknown, id: string): number[] | null {
  if (label === null) return null;
  if (typeof label === 'string') return parseRows(label.match(/.{1,9}/g) ?? []);
  if (Array.isArray(label)) {
    if (typeof label[0] === 'string') return parseRows(label);
    const digits = label.flat().map((digit) => digit ?? 0);
    return parseRows((digits.join('').match(/.{1,9}/g) ?? []) as string[]);
  }
  const wrapped = ['rows', 'digits', 'board', 'cells', 'expected'].find(
    (name) => name in (label as Entry),
  );
  if (!wrapped) throw new Error(`Cannot read the label of ${id}.`);
  return parseLabel((label as Entry)[wrapped], id);
}
