// Times puzzle generation in the committed Wasm: `npm run benchmark:generator [puzzles per level]`.
// Seeds match the native example, `cargo run --release -p sudoku-core --example generator_benchmark`.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { generate, initSync, Level } from '../lib/core-wasm/sudoku_wasm.js';

const samples = Number(process.argv[2] ?? 200);
initSync({ module: readFileSync(join(__dirname, '../lib/core-wasm/sudoku_wasm_bg.wasm')) });
for (const level of [Level.Easy, Level.Medium, Level.Hard, Level.Expert]) {
  const times: number[] = [];
  const clues: number[] = [];
  for (let seed = 0; seed < samples; seed++) {
    const started = performance.now();
    try {
      clues.push(generate(level, BigInt(seed)).filter(Boolean).length);
    } catch {
      // Counted below: a failure takes time but produces no clues.
    }
    times.push(performance.now() - started);
  }
  times.sort((a, b) => a - b);
  clues.sort((a, b) => a - b);
  const at = (share: number) => times[Math.ceil(times.length * share) - 1].toFixed(1);
  console.log(
    `${Level[level]}: made ${clues.length}/${samples}, median ${at(0.5)} ms, p95 ${at(0.95)} ms, ` +
      `worst ${at(1)} ms, clues ${clues[0]}–${clues.at(-1)} (median ${clues[clues.length >> 1]})`,
  );
}
