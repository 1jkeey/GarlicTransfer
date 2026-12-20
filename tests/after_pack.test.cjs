const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const afterPack = require('../build/after_pack.cjs');
const zlib = require('node:zlib');

// Function = Packed App
function packedApp(t, platform) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'garlic-pack-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const resources = platform === 'darwin' ? path.join(root, 'GarlicTransfer.app', 'Contents', 'Resources') : path.join(root, 'resources');
  fs.mkdirSync(path.join(resources, 'data'), { recursive: true });
  for (const name of ['PS4_Titles.tsv', 'PS5_Titles.tsv']) fs.copyFileSync(path.join(__dirname, '..', 'data', name), path.join(resources, 'data', name));
  for (const name of afterPack.WEBGPU_ONLY) fs.writeFileSync(path.join(root, name), 'dll');
  return { root, data: path.join(resources, 'data') };
}

test('Windows builds drop the WebGPU shader compiler and every build gzips the title lists', async t => {
  const win = packedApp(t, 'win32');
  await afterPack({ electronPlatformName: 'win32', appOutDir: win.root });
  for (const name of afterPack.WEBGPU_ONLY) assert.equal(fs.existsSync(path.join(win.root, name)), false, name);
  assert.deepEqual(fs.readdirSync(win.data).sort(), ['PS4_Titles.tsv.gz', 'PS5_Titles.tsv.gz']);
  for (const name of ['PS4_Titles.tsv', 'PS5_Titles.tsv']) {
    // What electron/titles.cjs readList does when only the .gz is there.
    assert.equal(zlib.gunzipSync(fs.readFileSync(path.join(win.data, `${name}.gz`))).toString('utf8'),
      fs.readFileSync(path.join(__dirname, '..', 'data', name), 'utf8'));
  }
  const linux = packedApp(t, 'linux');
  await afterPack({ electronPlatformName: 'linux', appOutDir: linux.root });
  assert.equal(fs.existsSync(path.join(linux.root, 'dxcompiler.dll')), true, 'only Windows builds carry these files');
  assert.ok(fs.existsSync(path.join(linux.data, 'PS5_Titles.tsv.gz')));
  const mac = packedApp(t, 'darwin');
  await afterPack({ electronPlatformName: 'darwin', appOutDir: mac.root });
  assert.ok(fs.existsSync(path.join(mac.data, 'PS4_Titles.tsv.gz')));
  assert.deepEqual(fs.readFileSync(path.join(mac.data, 'PS4_Titles.tsv.gz')), fs.readFileSync(path.join(win.data, 'PS4_Titles.tsv.gz')), 'same bytes every time (macOS universal merge)');
});

test('the build config keeps the size settings', () => {
  const build = require('../package.json').build;
  assert.equal(build.compression, 'maximum');
  assert.equal(build.afterPack, 'build/after_pack.cjs');
  assert.deepEqual(build.electronLanguages, ['en-US', 'zh-CN', 'pt-BR']);
});
