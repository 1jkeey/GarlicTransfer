// Transfer history, taskbar progress and the end-of-transfer notification.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { createHistoryStore, createTransferWatch, summaryLine } = require('../electron/transfer_watch.cjs');

// Function = Fake Window
function fakeWindow({ focused = false } = {}) {
  const calls = [];
  return {
    calls,
    isDestroyed: () => false,
    isFocused: () => focused,
    setProgressBar: (value, options) => calls.push(options ? [value, options.mode] : [value]),
    flashFrame: value => calls.push(['flash', value]),
  };
}

// Function = Watch
function watch(t, { focused = false } = {}) {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'gte-history-'));
  t.after(() => fs.rmSync(folder, { recursive: true, force: true }));
  const history = createHistoryStore(path.join(folder, 'transfer-history.json'));
  const window = fakeWindow({ focused });
  const notes = [];
  let clock = Date.UTC(2026, 11, 5, 10, 0, 0);
  const timers = [];
  const result = createTransferWatch({
    history, window: () => window, notify: note => notes.push(note), now: () => clock,
    setTimer: callback => { timers.push(callback); return timers.length; }, clearTimer: () => {},
  });
  return { result, history, window, notes, timers, tick: seconds => { clock += seconds * 1000; } };
}

test('a download records its saves, size and time, and moves the taskbar progress', t => {
  const { result, history, window, notes, tick } = watch(t);
  result.event('entries', { entries: [{ id: 3, name: 'ASTRO BOT' }, { id: 7, name: 'Demon\'s Souls' }] });
  result.begin('download');
  result.event('ready', {});
  result.event('status', { progress: { entryId: 3, current: 1, total: 2 } });
  result.event('file-progress', { path: 'a/sdimg', received: 512, total: 1024 });
  result.event('file-progress', { path: 'a/sdimg', received: 1024, total: 1024, complete: true });
  result.event('downloaded', { entryIds: [3, 7] });
  tick(42);
  result.event('done', { message: 'Disconnect sent. The console is rebooting.' });
  const [entry] = history.list();
  assert.equal(entry.kind, 'download');
  assert.equal(entry.outcome, 'done');
  assert.equal(entry.count, 2);
  assert.equal(entry.bytes, 1024);
  assert.equal(entry.seconds, 42);
  assert.deepEqual(entry.names, ['ASTRO BOT', 'Demon\'s Souls']);
  assert.deepEqual(window.calls.slice(0, 4), [[-1], [-1], [0], [0.5]]);
  assert.deepEqual(window.calls.at(-2), [-1]);
  assert.deepEqual(notes, [{ title: 'Download finished', body: 'Saves downloaded: 2.' }]);
  assert.deepEqual(window.calls.at(-1), ['flash', true]);
});

test('listing saves without downloading records nothing', t => {
  const { result, history, notes } = watch(t);
  result.begin('download');
  result.event('done', { metadataOnly: true, message: 'Save list ready.' });
  result.begin('download');
  result.event('ready', {});
  result.event('done', { message: 'Disconnect sent. The console is rebooting.' });
  assert.deepEqual(history.list(), []);
  assert.deepEqual(notes, []);
});

test('a failed upload is recorded with its reason and shows an error progress', t => {
  const { result, history, window, notes, timers } = watch(t);
  result.begin('upload', { names: ['ASTRO BOT (PPSA01325)'], count: 1 });
  assert.deepEqual(window.calls.at(-1), [2, 'indeterminate']);
  result.event('error', { message: 'The PS5 stopped answering before any save data was sent.' });
  const [entry] = history.list();
  assert.equal(entry.outcome, 'error');
  assert.equal(entry.message, 'The PS5 stopped answering before any save data was sent.');
  assert.deepEqual(entry.names, ['ASTRO BOT (PPSA01325)']);
  assert.deepEqual(window.calls.find(call => call[1] === 'error'), [1, 'error']);
  assert.equal(notes[0].title, 'Upload failed');
  timers[0]();
  assert.deepEqual(window.calls.at(-1), [-1]);
});

test('the history keeps the PS5 and user names, never IDs or addresses', t => {
  const { result, history } = watch(t);
  result.begin('upload', { names: ['ASTRO BOT (PPSA01325)'], count: 2, consoleName: 'PS5-Salon', userName: 'Alex' });
  result.event('done', { message: 'Save upload completed. The client may reboot to finish.' });
  result.begin('download', { consoleName: 'PS5-Salon' });
  result.event('ready', {});
  result.event('done', { message: 'Disconnect sent. The console is rebooting.' });
  assert.equal(history.list().length, 1, 'nothing downloaded, nothing recorded');
  const [upload] = history.list();
  assert.equal(upload.consoleName, 'PS5-Salon');
  assert.equal(upload.userName, 'Alex');
  const text = JSON.stringify(history.list());
  assert.doesNotMatch(text, /\d+\.\d+\.\d+\.\d+|[0-9a-f]{12}/i);
});

test('a stopped transfer and the summary line', t => {
  const { result, history, notes } = watch(t);
  result.begin('upload', { names: ['ASTRO BOT (PPSA01325)'], count: 1 });
  result.end('stopped', 'Transfer stopped.');
  assert.equal(history.list()[0].outcome, 'stopped');
  assert.equal(notes[0].title, 'Upload stopped');
  assert.equal(summaryLine({ kind: 'upload', outcome: 'done', count: 3, bytes: 13002342, seconds: 42 }),
    '[summary] upload done: 3 save(s), 12.4 MB in 42 s (302 KB/s)');
});

test('the history store keeps the newest 200 entries and can be cleared', t => {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'gt-history-'));
  t.after(() => fs.rmSync(folder, { recursive: true, force: true }));
  const store = createHistoryStore(path.join(folder, 'transfer-history.json'), { limit: 3 });
  for (let index = 0; index < 5; index++) store.add({ kind: 'download', outcome: 'done', count: index });
  assert.deepEqual(store.list().map(entry => entry.count), [4, 3, 2]);
  store.clear();
  assert.deepEqual(store.list(), []);
});

test('the main process records transfers and serves the history, the network check and the error lookup', () => {
  const main = fs.readFileSync(path.join(__dirname, '../electron/main.cjs'), 'utf8');
  const preload = fs.readFileSync(path.join(__dirname, '../electron/preload.cjs'), 'utf8');
  assert.match(main, /transferWatch\.event\(type, detail\);/);
  assert.match(main, /transferWatch\.begin\('download'/);
  assert.match(main, /transferWatch\.begin\('upload'/);
  assert.match(main, /transferWatch\.end\('stopped', 'Transfer stopped\.'\)/);
  for (const channel of ['history:list', 'history:clear', 'network:check', 'network:repair', 'help:error-lookup']) {
    assert.match(main, new RegExp(`ipcMain\\.handle\\('${channel}'`));
    assert.match(preload, new RegExp(`'${channel}'`));
  }
});

test('An upload of a queue keeps its queue in History; a bad queue is dropped', t => {
  const { result, history } = watch(t);
  result.begin('upload', { names: ['ASTRO BOT (PPSA01325)'], count: 1, queue: { id: 'qabc1', index: 2, size: 3 } });
  result.event('done', {});
  result.begin('upload', { names: ['Other'], count: 1, queue: { id: 'bad id!', index: 1, size: 2 } });
  result.event('done', {});
  const [second, first] = history.list();
  assert.deepEqual(first.queue, { id: 'qabc1', index: 2, size: 3 });
  assert.equal(second.queue, undefined);
});
