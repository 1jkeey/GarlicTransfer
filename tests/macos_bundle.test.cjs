const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const checkBundle = require('../build/check_macos_python.cjs');
const config = require('../electron-builder.macos.cjs');

test('macOS packaging requires both runtimes and their native dependencies', async t => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'garlic-macos-bundle-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const context = { packager: { projectDir: root } };
  await assert.rejects(checkBundle(context), /Missing portable macOS Python \(arm64\)/);
  for (const arch of ['arm64', 'x64']) {
    const runtime = path.join(root, 'build', 'macos-python', arch);
    fs.mkdirSync(path.join(runtime, 'bin'), { recursive: true });
    fs.writeFileSync(path.join(runtime, 'bin', 'python3'), 'test fixture');
    for (const name of ['cryptography', 'cffi', 'psutil']) {
      fs.mkdirSync(path.join(runtime, 'lib', 'python3.12', 'site-packages', name), { recursive: true });
    }
  }
  await checkBundle(context);
  fs.rmdirSync(path.join(root, 'build', 'macos-python', 'x64', 'lib', 'python3.12', 'site-packages', 'psutil'));
  await assert.rejects(checkBundle(context), /x64.*missing psutil/);
});

test('the universal Mac configuration embeds portable runtimes and excludes the Windows interpreter', () => {
  const runtimes = config.fileOptions.extraResources.filter(resource => resource.to === 'python');
  assert.equal(runtimes.length, 1);
  assert.equal(runtimes[0].from, 'build/macos-python');
  assert.equal(config.mac.target[0].arch[0], 'universal');
  const builderRequire = require('node:module').createRequire(require.resolve('app-builder-lib'));
  const matcher = builderRequire('minimatch');
  const minimatch = matcher.minimatch || matcher;
  for (const arch of ['arm64', 'x64']) {
    assert.ok(minimatch(`Contents/Resources/python/${arch}/bin/python3.12`, config.mac.universal.x64ArchFiles));
  }
  assert.ok(!minimatch('Contents/MacOS/GarlicTransfer', config.mac.universal.x64ArchFiles));
});

test('embedded Windows configuration retains application resources and one Python runtime', () => {
  const embedded = require('../electron-builder.embed.js');
  const resources = embedded.fileOptions.extraResources;
  assert.equal(resources.filter(resource => resource.to === 'python').length, 1);
  assert.equal(resources.find(resource => resource.to === 'python').from, 'build/python');
  assert.ok(resources.some(resource => resource.to === 'poc'));
  assert.ok(resources.some(resource => resource.to === 'data'));
  assert.deepEqual(embedded.fileOptions.files, ['electron/**/*']);
});
