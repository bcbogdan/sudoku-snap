// Node cannot fetch Wasm files as a browser does, so load them before any test runs.
const { readFileSync } = require('node:fs');
const { join } = require('node:path');
const backup = require('../../lib/backup-wasm/sudoku_backup_wasm.js');
const core = require('../../lib/core-wasm/sudoku_wasm.js');

const load = (file) => ({ module: readFileSync(join(__dirname, '../../lib', file)) });
core.initSync(load('core-wasm/sudoku_wasm_bg.wasm'));
backup.initSync(load('backup-wasm/sudoku_backup_wasm_bg.wasm'));
