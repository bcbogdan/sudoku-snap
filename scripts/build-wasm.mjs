// Rebuilds the committed Wasm engine. With --check, only verifies that it is current.
import { execFileSync } from 'node:child_process';
import { cpSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const output = join(root, 'lib/core-wasm');
const cargoHome = process.env.CARGO_HOME ?? join(homedir(), '.cargo');

const lock = readFileSync(join(root, 'Cargo.lock'), 'utf8');
const expected = /name = "wasm-bindgen"\nversion = "([^"]+)"/.exec(lock)[1];
const installed = execFileSync('wasm-bindgen', ['--version'], { encoding: 'utf8' }).trim();
if (installed !== `wasm-bindgen ${expected}`)
  throw new Error(
    `Found ${installed}. Run: cargo install wasm-bindgen-cli --version ${expected} --locked`,
  );

execFileSync(
  'cargo',
  [
    'build',
    '--locked',
    '--profile',
    'wasm',
    '--target',
    'wasm32-unknown-unknown',
    '-p',
    'sudoku-wasm',
  ],
  {
    cwd: root,
    stdio: 'inherit',
    env: {
      ...process.env,
      // Panic messages embed source paths, which would make each machine's build differ.
      RUSTFLAGS: `--remap-path-prefix=${cargoHome}=/cargo --remap-path-prefix=${root}=/sudoku/`,
    },
  },
);

const built = mkdtempSync(join(tmpdir(), 'sudoku-wasm-'));
try {
  execFileSync(
    'wasm-bindgen',
    [
      join(root, 'target/wasm32-unknown-unknown/wasm/sudoku_wasm.wasm'),
      '--target',
      'web',
      '--out-dir',
      built,
    ],
    { stdio: 'inherit' },
  );
  if (process.argv.includes('--check')) {
    const stale = readdirSync(built).filter(
      (file) => !readFileSync(join(built, file)).equals(readFileSync(join(output, file))),
    );
    if (stale.length)
      throw new Error(`${stale.join(', ')} does not match crates/. Run: npm run build:wasm`);
    console.log('The committed Wasm engine matches its source.');
  } else {
    cpSync(built, output, { recursive: true });
    console.log(`Wrote ${output}`);
  }
} finally {
  rmSync(built, { recursive: true, force: true });
}
