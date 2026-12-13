const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const os = require('node:os');
const path = require('node:path');
const { createHash } = require('node:crypto');
const { stageUpdate, cleanUpdates, launchUpdate } = require('../electron/background_update.cjs');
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
