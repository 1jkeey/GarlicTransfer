const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const os = require('node:os');
const path = require('node:path');
const { createHash } = require('node:crypto');
const { stageUpdate, cleanUpdates, launchUpdate, portableScript } = require('../electron/background_update.cjs');
const bytes = Buffer.from('mock installer');
const digest = createHash('sha256').update(bytes).digest('hex');
const update = { updateAvailable: true, backgroundInstall: true, latestVersion: '0.4.27',
  assetName: 'GarlicTransfer.Setup.0.4.27.exe', assetSize: bytes.length, assetDigest: 'sha256:' + digest,
  downloadUrl: 'https://github.com/earthonion/GarlicTransfer/releases/download/v0.4.27/GarlicTransfer.Setup.0.4.27.exe' };
test('verified download stages and is removed only after new version starts', async t => {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'garlic-update-test-'));
  t.after(() => fs.rm(root, { recursive: true, force: true }));
  const staged = await stageUpdate(update, root, { fetchImpl: async () => new Response(bytes) });
  assert.deepEqual(await fs.readFile(staged.filename), bytes);
  let args;
  launchUpdate(staged, { spawnImpl: (...values) => { args = values; return { on() {}, unref() {} }; } });
  assert.deepEqual(args[1], ['--updated', '/S', '--force-run']);
  await cleanUpdates(root, '0.4.26');
  assert.equal((await fs.readdir(root)).length, 1);
  await cleanUpdates(root, '0.4.27');
  assert.deepEqual(await fs.readdir(root), []);
});
test('wrong digest or size fails closed and removes partial download', async t => {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'garlic-update-test-'));
  t.after(() => fs.rm(root, { recursive: true, force: true }));
  await assert.rejects(stageUpdate({ ...update, assetDigest: 'sha256:' + '0'.repeat(64) }, root,
    { fetchImpl: async () => new Response(bytes) }), /checksum/);
  assert.deepEqual(await fs.readdir(root), []);
  await assert.rejects(stageUpdate({ ...update, assetDigest: '' }, root), /verified/);
});

test('the portable exe is replaced by a script once the app has closed, then started again', async t => {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'garlic-update-test-'));
  t.after(() => fs.rm(root, { recursive: true, force: true }));
  const portable = { ...update, installKind: 'portable', assetName: 'GarlicTransfer Portable 0.4.27.exe',
    downloadUrl: 'https://github.com/earthonion/GarlicTransfer/releases/download/v0.4.27/GarlicTransfer%20Portable%200.4.27.exe' };
  const staged = await stageUpdate(portable, root, { fetchImpl: async () => new Response(bytes) });
  assert.equal(staged.kind, 'portable');
  let args;
  launchUpdate(staged, { env: { PORTABLE_EXECUTABLE_FILE: 'C:\\Tools\\GarlicTransfer Portable.exe' }, spawnImpl: (...values) => { args = values; return { on() {}, unref() {} }; } });
  assert.equal(args[0], 'cmd.exe');
  const script = await fs.readFile(args[1][2], 'utf8');
  assert.match(script, /set "DST=C:\\Tools\\GarlicTransfer Portable\.exe"/);
  assert.match(script, /copy \/Y "%SRC%" "%DST%"/);
  assert.match(script, /start "" "%DST%"/);
  assert.throws(() => portableScript('a.exe', 'C:\\bad&name.exe'), /characters/);
  assert.throws(() => launchUpdate(staged, { env: {}, spawnImpl: () => ({ on() {}, unref() {} }) }), /portable exe was not found/);
});

test('the AppImage is swapped for the verified one and started again', async t => {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'garlic-update-test-'));
  t.after(() => fs.rm(root, { recursive: true, force: true }));
  const appImage = { ...update, installKind: 'appimage', assetName: 'GarlicTransfer-0.4.27.AppImage',
    downloadUrl: 'https://github.com/earthonion/GarlicTransfer/releases/download/v0.4.27/GarlicTransfer-0.4.27.AppImage' };
  const target = path.join(root, 'GarlicTransfer.AppImage');
  await fs.writeFile(target, 'old version');
  const staged = await stageUpdate(appImage, path.join(root, 'pending'), { fetchImpl: async () => new Response(bytes) });
  let args;
  launchUpdate(staged, { env: { APPIMAGE: target }, spawnImpl: (...values) => { args = values; return { on() {}, unref() {} }; } });
  assert.deepEqual(await fs.readFile(target), bytes);
  // Windows has no execute bits; AppImages only run on Linux anyway.
  if (process.platform !== 'win32') assert.equal((await fs.stat(target)).mode & 0o111, 0o111, 'the new AppImage can run');
  assert.deepEqual([args[0], args[1][2]], ['/bin/sh', target]);
  await assert.rejects(stageUpdate({ ...appImage, assetName: 'GarlicTransfer-0.4.27.deb' }, root), /verified/);
});
