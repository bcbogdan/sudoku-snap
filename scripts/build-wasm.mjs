// Rebuilds the committed Wasm modules. With --check, only verifies that they are current.
import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const modules = [
  { crate: 'sudoku-wasm', output: 'lib/core-wasm' },
  { crate: 'sudoku-scan-wasm', output: 'lib/scan-wasm' },
  { crate: 'sudoku-backup-wasm', output: 'lib/backup-wasm' },
];

const root = fileURLToPath(new URL('../', import.meta.url));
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
    ...modules.flatMap(({ crate }) => ['-p', crate]),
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

const checking = process.argv.includes('--check');
const stale = [];
for (const { crate, output } of modules) {
  const built = mkdtempSync(join(tmpdir(), 'sudoku-wasm-'));
  try {
    execFileSync(
      'wasm-bindgen',
      [
        join(root, `target/wasm32-unknown-unknown/wasm/${crate.replaceAll('-', '_')}.wasm`),
        '--target',
        'web',
        '--out-dir',
        built,
      ],
      { stdio: 'inherit' },
    );
    if (checking) {
      stale.push(
        ...readdirSync(built)
          .map((file) => [join(built, file), join(output, file)])
          .filter(
            ([fresh, committed]) =>
              !existsSync(join(root, committed)) ||
              !readFileSync(fresh).equals(readFileSync(join(root, committed))),
          )
          .map(([, committed]) => committed),
      );
    } else {
      cpSync(built, join(root, output), { recursive: true });
      console.log(`Wrote ${output}`);
    }
  } finally {
    rmSync(built, { recursive: true, force: true });
  }
}
if (stale.length)
  throw new Error(`${stale.join(', ')} does not match crates/. Run: npm run build:wasm`);
if (checking) console.log('The committed Wasm modules match their source.');
