// What only a release on GitHub, or a real macOS or Windows, would show wrong.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const file = name => fs.readFileSync(path.join(__dirname, '..', name), 'utf8');
const bundle = name => JSON.parse(file(`src-tauri/${name}`)).bundle;

test('the version is the same everywhere', () => {
  const { version } = JSON.parse(file('package.json'));
  for (const name of ['Cargo.toml', 'core/Cargo.toml']) assert.match(file(`src-tauri/${name}`), new RegExp(`^version = "${version}"$`, 'm'), name);
});

test('the macOS dmg opens without a license to accept', () => {
  // hdiutil waits for an answer then, and the automatic update cannot open it.
  for (const name of ['tauri.conf.json', 'tauri.macos.conf.json']) assert.equal(bundle(name).licenseFile, undefined);
});

test('the workflows use the Rust of rust-toolchain.toml', () => {
  const [, channel] = /^channel = "([\d.]+)"$/m.exec(file('rust-toolchain.toml'));
  const used = [...file('.github/workflows/build.yml').matchAll(/dtolnay\/rust-toolchain@(\S+)/g)].map(match => match[1]);
  assert.deepEqual([...new Set(used)], [channel]);
});

test('the texts shown by the backend follow the translations', () => {
  const { execFileSync } = require('node:child_process');
  execFileSync(process.execPath, [path.join(__dirname, '../scripts/backend-texts.cjs'), '--check'], { stdio: 'pipe' });
});
