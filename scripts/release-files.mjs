// Copies what `tauri build` made to dist/release, under the names of our
// releases. They say the system and the processor: the updater of the
// versions made with Electron (0.4.30 and before) finds its file by them.
//   node scripts/release-files.mjs [src-tauri/target/<target>/release]
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const { version } = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'));
const built = resolve(root, process.argv[2] || 'src-tauri/target/release');
const release = join(root, 'dist', 'release');

const found = (folder, end) => {
  const place = join(built, 'bundle', folder);
  return existsSync(place) ? readdirSync(place).filter(file => file.endsWith(end) && file.includes(`_${version}_`)).map(file => join(place, file)) : [];
};
const files = [
  [found('nsis', '-setup.exe'), `GarlicTransfer-Setup-${version}-x64.exe`],
  [[join(root, 'dist', 'portable.exe')].filter(existsSync), `GarlicTransfer-Portable-${version}-x64.exe`],
  [found('appimage', '.AppImage'), `GarlicTransfer-${version}-x86_64.AppImage`],
  [found('deb', '.deb'), `garlic-transfer_${version}_amd64.deb`],
  [found('dmg', '.dmg'), `GarlicTransfer-${version}-universal.dmg`],
].filter(([from]) => from.length);
if (!files.length) throw new Error(`Nothing to release in ${built}.`);

rmSync(release, { recursive: true, force: true });
mkdirSync(release, { recursive: true });
for (const [from, name] of files) {
  if (from.length > 1) throw new Error(`Several files for ${name}: ${from.join(', ')}`);
  copyFileSync(from[0], join(release, name));
  console.log(`${name}  ${(statSync(join(release, name)).size / 1048576).toFixed(1)} MB`);
}
