// Packs again, smaller, what `tauri build` made: same contents, better
// compression. Nothing to do on Windows (the setup already uses LZMA).
//   node scripts/shrink-packages.mjs [src-tauri/target/<target>/release]
import { chmodSync, closeSync, copyFileSync, createReadStream, createWriteStream, existsSync, mkdtempSync, openSync, readdirSync, readSync, renameSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { pipeline } from 'node:stream/promises';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const bundle = join(resolve(root, process.argv[2] || 'src-tauri/target/release'), 'bundle');
const run = (program, args, options = {}) => execFileSync(program, args, { stdio: ['ignore', 'pipe', 'inherit'], maxBuffer: 1 << 28, ...options }).toString();
const packages = (folder, end) => {
  const place = join(bundle, folder);
  return existsSync(place) ? readdirSync(place).filter(file => file.endsWith(end)).map(file => join(place, file)) : [];
};

// Runs `make(file, new file, work folder)`, then puts the new file in place.
async function shrink(file, make) {
  const work = mkdtempSync(join(tmpdir(), 'garlic-shrink-'));
  try {
    const before = statSync(file).size;
    const smaller = join(work, `smaller${file.slice(file.lastIndexOf('.'))}`);
    await make(file, smaller, work);
    const after = statSync(smaller).size;
    copyFileSync(smaller, `${file}.new`);
    renameSync(`${file}.new`, file);
    const size = bytes => (bytes / 1048576).toFixed(1);
    console.log(`${file.slice(bundle.length + 1)}: ${size(before)} -> ${size(after)} MB`);
  } finally { rmSync(work, { recursive: true, force: true }); }
}

for (const file of packages('deb', '.deb')) {
  await shrink(file, (from, to, work) => {
    run('dpkg-deb', ['-R', from, join(work, 'files')]);
    run('dpkg-deb', ['--root-owner-group', '-Zxz', '-z9', '-Sextreme', '-b', join(work, 'files'), to]);
  });
}

for (const file of packages('appimage', '.AppImage')) {
  await shrink(file, async (from, to, work) => {
    const offset = Number(run(from, ['--appimage-offset']).trim());
    if (!(offset > 0)) throw new Error('This AppImage does not say where its files start.');
    run('unsquashfs', ['-q', '-n', '-o', String(offset), '-d', join(work, 'files'), from]);
    // Descriptions of the libraries for scripting languages: the app has none.
    rmSync(join(work, 'files/usr/lib/girepository-1.0'), { recursive: true, force: true });
    // Zstandard: as quick to open as before (xz is 10 MB smaller and slower at every start).
    run('mksquashfs', [join(work, 'files'), join(work, 'files.squashfs'), '-root-owned', '-noappend', '-no-progress', '-quiet', '-comp', 'zstd', '-Xcompression-level', '22', '-b', '1M']);
    const start = Buffer.alloc(offset);
    const source = openSync(from, 'r');
    readSync(source, start, 0, offset, 0);
    closeSync(source);
    writeFileSync(to, start);
    await pipeline(createReadStream(join(work, 'files.squashfs')), createWriteStream(to, { flags: 'a' }));
    chmodSync(to, 0o755);
  });
}

// LZMA, read by macOS 10.15 and later.
for (const file of packages('dmg', '.dmg')) await shrink(file, (from, to) => { run('hdiutil', ['convert', from, '-format', 'ULMO', '-quiet', '-o', to]); });
