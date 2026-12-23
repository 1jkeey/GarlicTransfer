'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { companions, pairedFiles, saveLabel, stageExternalFiles } = require('../electron/external_files.cjs');

function folder(files) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'gte-external-'));
  const dir = path.join(root, 'CUSA12345');
  fs.mkdirSync(dir);
  for (const name of files) fs.writeFileSync(path.join(dir, name), name);
  return { root, dir };
}

test('a save and its .bin key belong together, both ways', () => {
  assert.deepEqual(companions('SAVEDATA00'), ['SAVEDATA00.bin']);
  assert.deepEqual(companions('sdimg_SAVEDATA00'), ['sdimg_SAVEDATA00.bin', 'SAVEDATA00.bin']);
  assert.deepEqual(companions('SAVEDATA00.BIN'), ['SAVEDATA00', 'sdimg_SAVEDATA00']);
});

test('choosing the PS4 save adds its key, choosing the key adds its save', () => {
  const { root, dir } = folder(['SAVEDATA00', 'SAVEDATA00.bin', 'OTHER', 'OTHER.bin']);
  try {
    const names = files => files.map(file => path.basename(file));
    assert.deepEqual(names(pairedFiles([path.join(dir, 'SAVEDATA00')])), ['SAVEDATA00', 'SAVEDATA00.bin']);
    assert.deepEqual(names(pairedFiles([path.join(dir, 'SAVEDATA00.bin')])), ['SAVEDATA00.bin', 'SAVEDATA00']);
    assert.deepEqual(names(pairedFiles([path.join(dir, 'SAVEDATA00'), path.join(dir, 'SAVEDATA00.bin')])), ['SAVEDATA00', 'SAVEDATA00.bin'],
      'both chosen: no duplicate');
    assert.equal(saveLabel(pairedFiles([path.join(dir, 'SAVEDATA00.bin')])), 'SAVEDATA00');
  } finally { fs.rmSync(root, { recursive: true, force: true }); }
});

test('a PS5 save without a key stays one file, used where it is', () => {
  const { root, dir } = folder(['sdimg_SAVE0']);
  try {
    const files = pairedFiles([path.join(dir, 'sdimg_SAVE0')]);
    assert.equal(stageExternalFiles(files, path.join(root, 'work')), path.join(dir, 'sdimg_SAVE0'));
    assert.equal(fs.existsSync(path.join(root, 'work')), false);
  } finally { fs.rmSync(root, { recursive: true, force: true }); }
});

test('a save with its key is copied into one folder that keeps the game ID', () => {
  const { root, dir } = folder(['SAVEDATA00', 'SAVEDATA00.bin']);
  try {
    const staged = stageExternalFiles(pairedFiles([path.join(dir, 'SAVEDATA00')]), path.join(root, 'external-files-1'));
    assert.equal(staged, path.join(root, 'external-files-1-CUSA12345', 'SAVEDATA00'));
    assert.deepEqual(fs.readdirSync(staged).sort(), ['SAVEDATA00', 'SAVEDATA00.bin']);
    assert.equal(fs.readFileSync(path.join(staged, 'SAVEDATA00.bin'), 'utf8'), 'SAVEDATA00.bin');
    assert.ok(fs.existsSync(path.join(dir, 'SAVEDATA00')), 'the originals stay');
  } finally { fs.rmSync(root, { recursive: true, force: true }); }
});
