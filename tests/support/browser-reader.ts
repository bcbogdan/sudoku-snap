import { createServer } from 'node:http';
import { mkdtemp, readFile } from 'node:fs/promises';
import path from 'node:path';
import { build } from 'vite';

/** Bundles the production photo reader and serves it, with its OCR assets, on localhost. */
export async function serveReader(port: number) {
  const root = process.cwd();
  const output = await mkdtemp(
    path.join(process.env.OCR_EVALUATION_TEMP_DIR ?? '/tmp/opencode', 'ocr-evaluation-'),
  );
  await build({
    configFile: false,
    publicDir: false,
    build: {
      outDir: output,
      lib: {
        entry: path.join(root, 'lib/localSudokuReader.ts'),
        formats: ['es'],
        fileName: () => 'reader.js',
      },
      minify: true,
    },
  });
  const server = createServer(async (req, res) => {
    try {
      const url = new URL(req.url!, 'http://localhost');
      if (url.pathname === '/') return void res.end('<title>Production OCR evaluation</title>');
      const base = url.pathname.startsWith('/vendor/') ? path.join(root, 'public') : output;
      const file = path.resolve(base, `.${url.pathname}`);
      if (!file.startsWith(`${base}/`)) throw new Error('Invalid path');
      res.setHeader(
        'Content-Type',
        file.endsWith('.js')
          ? 'application/javascript'
          : file.endsWith('.wasm')
            ? 'application/wasm'
            : 'application/octet-stream',
      );
      res.end(await readFile(file));
    } catch {
      res.statusCode = 404;
      res.end();
    }
  });
  await new Promise<void>((resolve, reject) => {
    server.once('error', reject);
    server.listen(port, '127.0.0.1', resolve);
  });
  return {
    url: `http://127.0.0.1:${port}`,
    close: () =>
      new Promise<void>((resolve, reject) =>
        server.close((error) => (error ? reject(error) : resolve())),
      ),
  };
}
