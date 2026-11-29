// Development preview serves exactly the static artifact deployed to Pages.
import http from 'node:http';
import { createReadStream } from 'node:fs';
import { stat, realpath } from 'node:fs/promises';
import { resolve, sep } from 'node:path';
import { buildSite } from './build.mjs';

const root = await realpath(await buildSite());
const port = Number(process.env.PORT ?? 18766);
const base = process.env.QWEN_BASE_PATH ?? '/';
if (!base.startsWith('/') || !base.endsWith('/')) throw new Error('QWEN_BASE_PATH must start and end with /.');
const isolated = process.env.QWEN_CROSS_ORIGIN_ISOLATION === '1';
const types = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm',
  '.svg': 'image/svg+xml', '.json': 'application/json' };

http.createServer(async (req, res) => {
  if (isolated) {
    res.setHeader('Cross-Origin-Opener-Policy', 'same-origin');
    res.setHeader('Cross-Origin-Embedder-Policy', 'require-corp');
  }
  res.setHeader('Cross-Origin-Resource-Policy', 'same-origin');
  if (!['GET', 'HEAD'].includes(req.method)) { res.writeHead(405).end(); return; }
  try {
    const path = decodeURIComponent(new URL(req.url, 'http://localhost').pathname);
    if (!path.startsWith(base)) { res.writeHead(404).end(); return; }
    const relative = path.slice(base.length) || 'index.html';
    const file = await realpath(resolve(root, relative));
    if (!file.startsWith(root + sep)) { res.writeHead(403).end(); return; }
    const info = await stat(file);
    if (!info.isFile()) throw new Error('not a file');
    const suffix = file.slice(file.lastIndexOf('.'));
    res.setHeader('Content-Type', types[suffix] ?? 'text/plain');
    res.setHeader('Content-Length', info.size);
    if (req.method === 'HEAD') { res.end(); return; }
    const stream = createReadStream(file);
    stream.on('error', () => res.destroy());
    res.on('close', () => stream.destroy());
    stream.pipe(res);
  } catch { res.writeHead(404).end('File unavailable'); }
}).listen(port, '127.0.0.1', () => console.log(`Spiro browser chat: http://127.0.0.1:${port}${base}`));
