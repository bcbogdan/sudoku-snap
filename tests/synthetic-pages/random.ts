export type Random = () => number;

/** Mulberry32: small, and the same everywhere. */
export function seeded(seed: number): Random {
  let state = seed;
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let value = Math.imul(state ^ (state >>> 15), 1 | state);
    value = (value + Math.imul(value ^ (value >>> 7), 61 | value)) ^ value;
    return ((value ^ (value >>> 14)) >>> 0) / 2 ** 32;
  };
}

export const between = (random: Random, low: number, high: number) => low + (high - low) * random();

export const pick = <T>(random: Random, items: readonly T[]) =>
  items[Math.floor(random() * items.length)];

export function shuffled<T>(random: Random, items: readonly T[]): T[] {
  const result = [...items];
  for (let last = result.length - 1; last > 0; last--) {
    const other = Math.floor(random() * (last + 1));
    [result[last], result[other]] = [result[other], result[last]];
  }
  return result;
}

/** Consistent clues, without a promise of a unique solution. */
export function randomPuzzle(random: Random): number[][] {
  const order = () =>
    shuffled(random, [0, 1, 2]).flatMap((box) =>
      shuffled(random, [0, 1, 2]).map((line) => 3 * box + line),
    );
  const [rows, columns] = [order(), order()];
  const digits = shuffled(random, [1, 2, 3, 4, 5, 6, 7, 8, 9]);
  const kept = new Set(
    shuffled(
      random,
      Array.from({ length: 81 }, (_, index) => index),
    ).slice(0, Math.round(between(random, 24, 36))),
  );
  return rows.map((row, y) =>
    columns.map((column, x) =>
      kept.has(9 * y + x) ? digits[(3 * (row % 3) + Math.floor(row / 3) + column) % 9] : 0,
    ),
  );
}
