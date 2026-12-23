// src/bridge.ts: the commands and the events between the page and the backend.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { JSDOM } = require('jsdom');

const root = path.join(__dirname, '..');
const code = fs.readFileSync(path.join(root, 'dist/ui/bridge.js'), 'utf8');

function page({ start = {}, answer = () => null, preferences = {} } = {}) {
  const calls = [], callbacks = new Map();
  const dom = new JSDOM('<!doctype html><body><div id="zone"></div></body>', { url: 'http://tauri.localhost/', runScripts: 'outside-only' });
  const { window } = dom;
  for (const [key, value] of Object.entries(preferences)) window.localStorage.setItem(key, value);
  window.garlicStart = start;
  let index = 0;
  window.__TAURI_INTERNALS__ = {
    transformCallback(callback) { callbacks.set(++index, callback); return index; },
    unregisterCallback: id => callbacks.delete(id),
    invoke: async (name, args) => { calls.push([name, args]); return answer(name, args); },
  };
  window.document.elementFromPoint = () => window.document.getElementById('zone');
  window.eval(code);
  let sent = 0;
  const emit = (name, detail) => callbacks.get(1)({ message: { name, detail }, index: sent++ });
  return { window, calls, emit };
}

test('a command goes with its options, and its error is a plain sentence', async () => {
  const { window, calls } = page({ answer: (name, args) => { if (args.command === 'transfer:pair') throw 'The PS5 left.'; return name === 'call' ? 7 : null; } });
  assert.equal(calls[0][0], 'connect');
  assert.equal(await window.saveTransfer.exportEntryZip('/out', 3, 'a.zip', true), 7);
  assert.deepEqual(JSON.parse(JSON.stringify(calls.at(-1)[1])), { command: 'dialog:export-zip', args: [{ output: '/out', entryId: 3, suggestedName: 'a.zip', storage: true }] });
  await assert.rejects(window.saveTransfer.pair({}), error => error.message === 'The PS5 left.');
});

test('events reach their listeners until they leave', () => {
  const { window, emit } = page();
  const seen = [];
  const stop = window.saveTransfer.onEvent(event => seen.push(event.type));
  emit('transfer:event', { type: 'log' });
  emit('save-editor:event', { type: 'job' });
  stop();
  emit('transfer:event', { type: 'done' });
  assert.deepEqual(seen, ['log']);
});

test('the account names are saved before closing, or the reason is given', async () => {
  const { window, calls, emit } = page();
  let problem = null, resumed = 0;
  window.saveAccounts.onBeforeClose(async () => { if (problem) throw new Error(problem); }, () => resumed++);
  emit('accounts:flush');
  await new Promise(setImmediate);
  problem = 'This name is already used.';
  emit('accounts:flush');
  await new Promise(setImmediate);
  emit('accounts:close-cancelled');
  assert.deepEqual(calls.filter(([name]) => name === 'flushed').map(([, args]) => args.error), [null, 'This name is already used.']);
  assert.equal(resumed, 1);
});

test('a file dropped on the window keeps its path', () => {
  const { window, emit } = page();
  const zone = window.document.getElementById('zone'), seen = [];
  let accept = true;
  for (const type of ['dragenter', 'dragover', 'drop', 'dragleave']) {
    zone.addEventListener(type, event => { event.preventDefault(); if (accept) event.dataTransfer.dropEffect = 'copy'; seen.push([type, event.dataTransfer.types.join(), event.dataTransfer.files.map(file => file.path).join(), event.dataTransfer.items.length]); });
  }
  const at = { x: 10, y: 10 };
  emit('app:drag', { type: 'dragenter', paths: ['C:\\saves\\SAVE.zip'], ...at });
  emit('app:drag', { type: 'dragover', paths: [], ...at });
  emit('app:drag', { type: 'drop', paths: ['C:\\saves\\SAVE.zip'], ...at });
  emit('app:drag', { type: 'dragenter', paths: [], ...at });
  emit('app:drag', { type: 'dragleave', paths: [], ...at });
  assert.deepEqual(seen, [['dragenter', 'Files', 'C:\\saves\\SAVE.zip', 1], ['dragover', 'Files', '', 0], ['drop', 'Files', 'C:\\saves\\SAVE.zip', 1],
    ['dragenter', 'Files', '', 0], ['dragleave', 'Files', '', 0]]);
  // Refused by the zone: no drop, like in a browser.
  accept = false;
  seen.length = 0;
  emit('app:drag', { type: 'dragover', paths: [], ...at });
  emit('app:drag', { type: 'drop', paths: ['C:\\saves\\SAVE.zip'], ...at });
  assert.deepEqual(seen.map(([type]) => type), ['dragenter', 'dragover', 'dragleave']);
});

test('the preferences of the Electron versions come once, and never replace newer ones', () => {
  const { window } = page({ start: { platform: 'win32', preferences: { 'garlic.a': 'old', 'garlic.b': 'old' } }, preferences: { 'garlic.b': 'new' } });
  assert.deepEqual([window.localStorage.getItem('garlic.a'), window.localStorage.getItem('garlic.b')], ['old', 'new']);
  assert.equal(window.saveTransfer.firewallAvailable, true);
});

test('every command of the page exists in the backend', async () => {
  const { window, calls } = page();
  for (const group of ['saveTransfer', 'saveAccounts', 'saveEditor']) {
    for (const [name, command] of Object.entries(window[group])) {
      if (typeof command === 'function' && !name.startsWith('on')) await command({});
    }
  }
  const folder = path.join(root, 'src-tauri/core/src');
  const rust = fs.readdirSync(folder, { recursive: true }).filter(name => name.endsWith('.rs')).map(name => fs.readFileSync(path.join(folder, name), 'utf8')).join('\n');
  const commands = [...new Set(calls.filter(([name]) => name === 'call').map(([, args]) => args.command))];
  assert.ok(commands.length > 100, String(commands.length));
  for (const command of commands) assert.ok(rust.includes(`"${command}"`) || rust.includes(`"${command.split(':')[1]}"`), command);
});
