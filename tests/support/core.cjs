// Node cannot fetch the Wasm file as a browser does, so load it before any test runs.
const { readFileSync } = require('node:fs');
const { join } = require('node:path');
const { initSync } = require('../../lib/core-wasm/sudoku_wasm.js');

initSync({ module: readFileSync(join(__dirname, '../../lib/core-wasm/sudoku_wasm_bg.wasm')) });
