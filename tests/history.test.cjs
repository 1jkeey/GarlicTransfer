// History page (history.js): items, totals, most frequent errors and filter.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { JSDOM } = require('jsdom');

const html = fs.readFileSync(path.join(__dirname, '../electron/index.html'), 'utf8');
const page = html.match(/<section id="historyPage"[\s\S]*?<\/section>/)[0];

const entries = [
  { kind: 'upload', outcome: 'error', finished: '2026-12-12T10:00:00Z', seconds: 112, count: 1, bytes: 0,
    names: ['Resident Evil 4 (PPSA04264)'], consoleName: 'PS5-Salon', userName: 'Alex', message: 'The PS5 closed the connection.' },
  { kind: 'download', outcome: 'error', finished: '2026-12-12T09:00:00Z', seconds: 30, count: 0, bytes: 0, names: [],
    message: 'The PS5 closed the connection.' },
  { kind: 'download', outcome: 'done', finished: '2026-12-12T08:00:00Z', seconds: 545, count: 7, bytes: 734003200,
    names: ['ASTRO BOT', 'Returnal'], consoleName: 'PS5-Salon' },
];

// Function = Page
async function historyPage(t, list = entries) {
  const dom = new JSDOM(`<button data-page="history">History</button>${page.replace(' hidden>', '>')}`);
  t.after(() => dom.window.close());
  const history = require('../electron/history.js');
  const calls = { cleared: 0 };
  const api = {
    history: async () => list,
    clearHistory: async () => { calls.cleared++; return []; },
  };
  assert.equal(history.wireHistory(api, dom.window.document, async () => true), true);
  await new Promise(resolve => setTimeout(resolve, 10));
  return { dom, document: dom.window.document, calls };
}

test('History lists the transfers newest first with totals and the most frequent error', async t => {
  const { document } = await historyPage(t);
  const items = [...document.querySelectorAll('#historyList .history-item')];
  assert.deepEqual(items.map(item => `${item.dataset.kind}:${item.dataset.outcome}`), ['upload:error', 'download:error', 'download:done']);
  assert.equal(items[0].querySelector('strong').textContent, 'Upload failed');
  assert.equal(items[0].querySelector('.history-place').textContent, 'PS5-Salon · Alex');
  assert.equal(items[0].querySelector('.history-reason').textContent, 'The PS5 closed the connection.');
  assert.equal(items[2].querySelector('.history-facts').textContent, '7 save(s) · 700.0 MB · 9 min 5 s');
  assert.equal(document.getElementById('historyStats').hidden, false);
  assert.equal(document.getElementById('historyStatTransfers').textContent, '3');
  assert.equal(document.getElementById('historyStatSuccess').textContent, '33 %');
  assert.equal(document.getElementById('historyStatSaves').textContent, '7');
  assert.deepEqual([...document.querySelectorAll('#historyStatErrorList li')].map(item => item.textContent), ['The PS5 closed the connection. (2)']);
  assert.equal(document.getElementById('historySummary').textContent, '3 transfer(s), 7 save(s) moved.');
});

test('History filters by game, PS5 or user and by kind, and can be cleared', async t => {
  const { dom, document, calls } = await historyPage(t);
  const search = document.getElementById('historySearch');
  search.value = 'returnal';
  search.dispatchEvent(new dom.window.Event('input'));
  assert.deepEqual([...document.querySelectorAll('#historyList .history-item')].map(item => item.hidden), [true, true, false]);
  search.value = 'nothing like this';
  search.dispatchEvent(new dom.window.Event('input'));
  assert.equal(document.getElementById('historyNoMatch').hidden, false);
  search.value = '';
  search.dispatchEvent(new dom.window.Event('input'));
  const kind = document.getElementById('historyKind');
  kind.value = 'upload';
  kind.dispatchEvent(new dom.window.Event('change'));
  assert.deepEqual([...document.querySelectorAll('#historyList .history-item')].map(item => item.hidden), [false, true, true]);
  document.getElementById('historyClearBtn').click();
  await new Promise(resolve => setTimeout(resolve, 10));
  assert.equal(calls.cleared, 1);
  assert.equal(document.getElementById('historyList').childElementCount, 0);
  assert.equal(document.getElementById('historyEmpty').hidden, false);
  assert.equal(document.getElementById('historyStats').hidden, true);
});

test('an empty history says so', async t => {
  const { document } = await historyPage(t, []);
  assert.equal(document.getElementById('historyEmpty').hidden, false);
  assert.equal(document.getElementById('historyClearBtn').disabled, true);
});

test('the page and its script are in the window', () => {
  assert.match(html, /data-page="history"/);
  assert.match(html, /<script src="history\.js"><\/script>/);
});
