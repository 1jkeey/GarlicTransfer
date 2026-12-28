// Gathers the files the app reads next to its exe, in dist/resources:
// the Python backend, the skins, and Python itself on Windows and macOS. `--pack` also packs them for the portable exe.
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { dirname, extname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { brotliCompressSync, constants } from 'node:zlib';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const target = join(root, 'dist', 'resources');
const python = !process.argv.includes('--no-python');
// Tauri says for which system it builds: it can be Windows from Linux.
const windows = process.argv.includes('--windows') || process.env.TAURI_ENV_PLATFORM === 'windows' || process.platform === 'win32' && python;

rmSync(target, { recursive: true, force: true });
function copy(from, to, keep = () => true) {
  cpSync(join(root, from), join(target, to), { recursive: true, dereference: true, filter: file => !/__pycache__|\.pyc$/.test(file) && (statSync(file).isDirectory() || keep(file.replaceAll('\\', '/'))) });
}
copy('poc', 'poc', file => /\/poc\/(?:dt_[^/]*\.py|templates\/single-save\.db|local_worker\/(?:BUILD-METADATA\.json|LICENSE|UPSTREAM\.md|README\.md))$/.test(file));
copy('data/PlayStation-Titles-LICENSE.txt', 'data/PlayStation-Titles-LICENSE.txt'); // the lists are in the app
copy('data/skins', 'data/skins');
copy('requirements.txt', 'requirements.txt');
copy('LICENSE', 'LICENSE');
if (windows) {
  if (!existsSync(join(root, 'build/windows-python/python.exe'))) throw new Error('build/windows-python is missing: run python build/bundle_windows_python.py first.');
  copy('build/windows-python', 'python');
  copy('Garlic-Firewall-Helper.bat', 'Garlic-Firewall-Helper.bat');
}
// Both architectures: the app is universal and starts the Python of its own.
if (process.platform === 'darwin' && !windows && python) {
  for (const arch of ['arm64', 'x64']) {
    const site = `build/macos-python/${arch}/lib/python3.12/site-packages`;
    for (const needed of [`build/macos-python/${arch}/bin/python3`, `${site}/cryptography`, `${site}/psutil`]) {
      if (!existsSync(join(root, needed))) throw new Error(`${needed} is missing: run python3 build/bundle_macos_python.py first.`);
    }
  }
  copy('build/macos-python', 'python');
}
// Empty folders left by the filters.
(function prune(folder) {
  for (const entry of readdirSync(folder, { withFileTypes: true })) if (entry.isDirectory()) prune(join(folder, entry.name));
  if (!readdirSync(folder).length) rmSync(folder, { recursive: true });
})(target);
mkdirSync(target, { recursive: true });
if (process.argv.includes('--pack')) {
  // Size of the list, the list ([[path, size]...]), then every file: read by
  // src-tauri/src/portable.rs. Compressed as one block, files of a kind together.
  const files = readdirSync(target, { recursive: true, withFileTypes: true }).filter(entry => entry.isFile())
    .map(entry => join(entry.parentPath, entry.name).slice(target.length + 1).replaceAll('\\', '/'))
    .sort((a, b) => extname(a).localeCompare(extname(b)) || a.localeCompare(b));
  const parts = files.map(file => readFileSync(join(target, file)));
  const list = Buffer.from(JSON.stringify(files.map((file, index) => [file, parts[index].length])));
  const size = Buffer.alloc(4);
  size.writeUInt32LE(list.length);
  const { BROTLI_PARAM_QUALITY, BROTLI_PARAM_LGWIN } = constants;
  writeFileSync(join(root, 'dist', 'resources.pack'), brotliCompressSync(Buffer.concat([size, list, ...parts]), { params: { [BROTLI_PARAM_QUALITY]: 11, [BROTLI_PARAM_LGWIN]: 24 } }));
}
console.log(`Files of the app ready in dist/resources${windows ? ', with Python for Windows' : ''}.`);
