// US-026: self-contained static app, with no models or development dependencies.
import { copyFile, mkdir, readFile, writeFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { resolve, dirname, join, sep } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const source = dirname(fileURLToPath(import.meta.url));
export async function buildSite(destination = join(source, 'dist')) {
  const runtime = join(source, 'node_modules/@wllama/wllama');
  const pkg = JSON.parse(await readFile(join(runtime, 'package.json'), 'utf8'));
  if (pkg.version !== '4.0.0') throw new Error('Install the pinned dependencies with npm ci.');
  const output = resolve(destination);
  if (output === dirname(output) || output === source || source.startsWith(output + sep)) throw new Error('Output must not overwrite source.');
  const files = [
    ['index.html', join(source, 'index.html')],
    ['main.js', join(source, 'main.js')],
    ['engine.js', join(source, 'engine.js')],
    ['spiro-mark.svg', resolve(source, '../../docs/_static/spiro-mark.svg')],
    ['vendor/wllama/index.js', join(runtime, 'esm/index.js')],
    ['vendor/wllama/wasm/wllama.wasm', join(runtime, 'esm/wasm/wllama.wasm')],
    ['vendor/wllama/LICENCE', join(runtime, 'LICENCE')],
  ];
  const manifest = { app: 'spiro-browser-chat', runtime: { name: pkg.name, version: pkg.version },
    modelIncluded: false, files: [] };
  for (const [name, original] of files) {
    const target = join(output, name);
    await mkdir(dirname(target), { recursive: true });
    await copyFile(original, target);
    const data = await readFile(target);
    manifest.files.push({ path: name, bytes: data.length,
      sha256: createHash('sha256').update(data).digest('hex') });
  }
  await writeFile(join(output, 'build-manifest.json'), JSON.stringify(manifest, null, 2) + '\n');
  return output;
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  console.log(await buildSite(process.argv[2]));
}
