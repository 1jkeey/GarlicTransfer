const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { archiveFileName } = require('../dist/ui/archive_name.js');

const root = path.join(__dirname, '..');

test('the Library exposes the complete local workflow', () => {
  const html = fs.readFileSync(path.join(root, 'dist/ui', 'index.html'), 'utf8');
  const bridge = fs.readFileSync(path.join(root, 'src/bridge.ts'), 'utf8');
  const renderer = fs.readFileSync(path.join(root, 'src/my_saves.ts'), 'utf8');
  for (const id of [
    'classicLibraryTree', 'cmpLibraryTree', 'localUserSelect', 'chooseSaveStorageBtn', 'chooseSaveStorageSettingsBtn', 'saveStorageRoot', 'saveStoragePath', 'decryptExternalBtn', 'mySaveDecryptBtn', 'mySaveResignBtn',
    'mySaveExportBtn', 'mySaveImportBtn', 'exportDecryptedBtn', 'addFilesBtn',
    'encryptSaveBtn', 'editorMode', 'editorSearch', 'editorOffset', 'editorRevert', 'saveFileBtn', 'saveEncryptFileBtn', 'saveMoreBtn', 'decryptExportBtn', 'deleteFileBtn',
    'uploadSaveBtn', 'uploadEncryptedBtn', 'workspaceMoreBtn', 'fileMoreBtn',
    'resignDialog', 'resignAccountSelect', 'resignAccountId', 'confirmResignBtn',
    'readyResignDialog', 'resignExportBtn', 'resignMoveBtn',
  ]) {
    assert.match(html, new RegExp(`id="${id}"`));
  }
  assert.match(html, /data-page="library"/);
  for (const id of ['localConsoleSelect', 'chooseLocalPcFolderBtn', 'localPcFolderLabel', 'legacyTransferPaths', 'myTitleEntries', 'mySaveEntries', 'mySavesBackBtn', 'browseLocalBtn', 'localBrowser']) {
    assert.doesNotMatch(html, new RegExp(`id="${id}"`));
  }
  assert.doesNotMatch(html, /data-action="(?:output|metadata|assets)"/);
  assert.match(renderer, /operation: 'decrypt'/);
  assert.match(renderer, /operation: 'encrypt'/);
  for (const method of ['prepareResign', 'finishResign', 'releaseResign']) {
    assert.match(renderer, new RegExp(`window\\.saveEditor\\.${method}\\(`));
  }
  assert.match(renderer, /editorDirty/);
  for (const method of ['chooseInput', 'localFile', 'storageState', 'storageInventory', 'backupLocal', 'encryptLocal', 'read', 'write', 'add', 'delete', 'downloadFile', 'downloadArchive', 'run', 'prepareResign', 'finishResign', 'releaseResign']) {
    assert.match(bridge, new RegExp(`${method}:`));
  }
});

test('hex editor includes UTF-8 text and parses it back losslessly', () => {
  const source = fs.readFileSync(path.join(root, 'src/my_saves.ts'), 'utf8');
  const start = source.indexOf('function bytesToHex');
  const end = source.indexOf('function updateEditorByteCount');
  const context = {
    window: { EditorBytes: require('../dist/ui/editor_bytes.js') },
    myControls: {
      editorMode: { value: 'hex' },
      fileEditor: { value: '' },
    },
    TextEncoder,
  };
  vm.runInNewContext(source.slice(start, end), context);
  const original = new Uint8Array([0x41, 0x00, 0x42, 0x7e, 0x80]);
  const formatted = context.bytesToHex(original);
  assert.match(formatted, /\|A\.B~\.\|/);
  context.myControls.fileEditor.value = formatted;
  assert.deepEqual([...context.editorBytes()], [...original]);
});

test('archive names match the website title, title ID, and operation suffix', () => {
  assert.equal(archiveFileName('Grand Theft Auto VI', 'PPSA01547', 'decrypt'), 'Grand_Theft_Auto_VI_PPSA01547_dec.zip');
  assert.equal(archiveFileName('Grand Theft Auto VI', 'PPSA01547', 'encrypt'), 'Grand_Theft_Auto_VI_PPSA01547_enc.zip');
  assert.equal(archiveFileName('A/B: Game?', 'PPSA12345', 'resign'), 'AB_Game_PPSA12345_enc.zip');
  assert.equal(archiveFileName('', '', 'encrypt'), 'save_save_enc.zip');
});
