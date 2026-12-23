// GarlicSaves queue and workers online.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { JSDOM } = require('jsdom');
const { NOW, FULL, LIVE, stats } = require('./support/garlic_stats.cjs');

test('the sidebar shows the load and hides it while a jailbroken PS5 makes the keys', async () => {
  const dom = new JSDOM(`<input id="useRemoteOracle" type="checkbox" checked>
    <button id="garlicStatus" hidden><span id="garlicStatusDetail"></span></button>`, { url: 'http://localhost/', runScripts: 'outside-only' });
  const { window } = dom;
  try {
    window.eval(fs.readFileSync(path.join(__dirname, '../dist/ui/garlic_status_ui.js'), 'utf8'));
    let status = { queued: 9, workersOnline: 3, level: 'busy' };
    const api = { garlicStatus: async () => status };
    const ui = window.GarlicStatusUi;
    ui.wireGarlicStatus(api, { setTimer: () => 0 });
    const badge = window.document.getElementById('garlicStatus');
    badge.click();
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(badge.hidden, false);
    assert.equal(badge.dataset.level, 'busy');
    assert.equal(window.document.getElementById('garlicStatusDetail').textContent, 'Busy: 9 waiting, 3 workers');
    status = { error: 'offline' };
    window.document.getElementById('useRemoteOracle').checked = false;
    window.document.getElementById('useRemoteOracle').dispatchEvent(new window.Event('change'));
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(badge.hidden, true, 'hidden while a jailbroken PS5 makes the keys');
    assert.deepEqual(ui.garlicStatusText({ error: 'x' }).level, 'unknown');
    // The sidebar shows the same queue as the panel's big tile.
    const both = { level: 'busy', queued: 436, freeQueued: 397, priorityQueued: 4, workersOnline: 36 };
    assert.equal(ui.garlicStatusText(both).text, 'Busy: 397 waiting, 36 workers', 'free queue, like the panel');
    assert.equal(ui.garlicStatusText(both, true).text, 'Busy: 4 waiting, 36 workers', 'a member sees the Priority Queue');
    assert.equal(ui.garlicStatusText({ level: 'ok', queued: 3, workersOnline: 12 }).text, '12 workers online, 3 waiting', 'older server: all queues');
  } finally {
    dom.window.close();
  }
});

test('the statistics panel draws the load, the tiles and the jobs by operation, and keeps old values when a refresh fails', () => {
  const { render } = require('../dist/ui/garlic_stats_view.js');
  const dom = new JSDOM('<div id="panel"></div>');
  const panel = dom.window.document.getElementById('panel');
  const status = stats(FULL);
  render(panel, status, { language: 'en', now: NOW });
  assert.match(panel.querySelector('.gs-pill').textContent, /Busy/);
  assert.equal(panel.querySelector('.gs-pill').classList.contains('gs-busy'), true);
  assert.match(panel.querySelector('.gs-updated').textContent, /minute ago|minutes ago/);
  assert.deepEqual([...panel.querySelectorAll('.gs-tile-hero .gs-value')].map(node => node.textContent), ['6/500', '4', '37']);
  const queue = panel.querySelector('.gs-tile-hero');
  assert.equal(queue.classList.contains('gs-over'), false, 'busy, but under the free queue limit: not red');
  assert.match(panel.textContent, /About 1\.5 job\(s\) waiting per worker/);
  assert.match(panel.textContent, /12,840/);
  assert.deepEqual([...panel.querySelectorAll('.gs-op-name')].map(node => node.textContent), ['Transfer keys (PPR)', 'Decrypt']);
  assert.equal(panel.querySelector('.gs-op-fill').style.getPropertyValue('--share'), '100%');
  assert.equal(panel.querySelectorAll('svg.gs-icon').length, 13);
  render(panel, { error: 'offline' }, { language: 'en', now: NOW, previous: status });
  assert.match(panel.textContent, /Could not refresh the statistics/);
  assert.match(panel.textContent, /12,840/, 'the last values stay');
  render(panel, { error: 'offline' }, { language: 'en', now: NOW });
  assert.match(panel.textContent, /Statistics unavailable/);
  render(panel, { error: 'offline' }, { language: 'fr', now: NOW, previous: status });
  assert.match(panel.textContent, /12\s840/, 'numbers in the interface language');
  dom.window.close();
});

test('pushed updates repaint the sidebar and the open panel only when GarlicSaves changed', async () => {
  const dom = new JSDOM(`<input id="useRemoteOracle" type="checkbox" checked>
    <button id="garlicStatus" hidden><span id="garlicStatusDetail"></span></button><div id="log"></div>
    <dialog id="garlicStatsDialog"><div id="garlicStatsBody"></div><button id="garlicStatsRefresh"></button><span id="garlicStatsChecked"></span></dialog>`, { url: 'http://localhost/', pretendToBeVisual: true, runScripts: 'outside-only' });
  const { window } = dom;
  try {
    window.HTMLDialogElement.prototype.showModal = function () { this.open = true; };
    window.HTMLDialogElement.prototype.close = function () { this.open = false; this.dispatchEvent(new window.Event('close')); };
    window.eval(fs.readFileSync(path.join(__dirname, '../dist/ui/garlic_stats_view.js'), 'utf8'));
    window.eval(fs.readFileSync(path.join(__dirname, '../dist/ui/garlic_status_ui.js'), 'utf8'));
    let listener = null;
    const watches = [];
    let renders = 0;
    const realRender = window.GarlicStatsView.render;
    window.GarlicStatsView.render = (...args) => { renders++; return realRender(...args); };
    const status = { queued: 4, workersOnline: 8, level: 'ok', details: {} };
    const api = { garlicStatus: async () => status, watchGarlicStatus: on => watches.push(on), onGarlicStatus: fn => { listener = fn; } };
    window.GarlicStatusUi.wireGarlicStatus(api, { setTimer: () => { throw new Error('no page timer when the main process pushes'); } });
    window.document.getElementById('garlicStatus').click();
    await new Promise(resolve => setImmediate(resolve));
    await new Promise(resolve => setImmediate(resolve));
    assert.deepEqual(watches, [true]);
    const detail = window.document.getElementById('garlicStatusDetail');
    assert.equal(detail.textContent, '8 workers online, 4 waiting');
    const after = renders;
    listener({ status: { ...status }, checkedAt: '2026-12-07T20:00:05.000Z' });
    assert.equal(renders, after, 'same figures: the panel is not drawn again');
    assert.match(window.document.getElementById('garlicStatsChecked').textContent, /Checked at/);
    listener({ status: { ...status, queued: 30, level: 'busy' }, checkedAt: '2026-12-07T20:00:10.000Z' });
    assert.equal(renders, after + 1);
    assert.equal(detail.textContent, 'Busy: 30 waiting, 8 workers');
    window.document.getElementById('useRemoteOracle').checked = false;
    window.document.getElementById('useRemoteOracle').dispatchEvent(new window.Event('change'));
    window.document.getElementById('garlicStatsDialog').close();
    assert.deepEqual(watches, [true, false], 'the main process stops once nothing shows the status');
  } finally {
    dom.window.close();
  }
});

test('"Jobs waiting" turns red only above the free queue limit of 500, and back', () => {
  const { render, FREE_QUEUE_LIMIT } = require('../dist/ui/garlic_stats_view.js');
  assert.equal(FREE_QUEUE_LIMIT, 500);
  const dom = new JSDOM('<div id="panel"></div>');
  const panel = dom.window.document.getElementById('panel');
  const tiles = () => [...panel.querySelectorAll('.gs-tile-hero')];
  for (const [queued, over] of [[500, false], [501, true], [1204, true], [12, false]]) {
    render(panel, stats(FULL, { queued }), { language: 'en', now: NOW });
    const [queue, workers, online] = tiles();
    assert.equal(queue.classList.contains('gs-over'), over, `${queued} waiting`);
    assert.equal(queue.querySelector('.gs-value').textContent, `${queued.toLocaleString('en')}/500`);
    assert.equal(Boolean(queue.querySelector('.gs-limit')), over);
    for (const tile of [workers, online]) assert.equal(tile.classList.contains('gs-over'), false, 'only the queue turns red');
  }
  render(panel, stats(FULL, { queued: 1204 }), { language: 'fr', now: NOW });
  assert.match(panel.querySelector('.gs-tile-hero .gs-value').textContent, /^1\s204\/500$/);
  dom.window.close();
});

test('without the Priority Queue the panel shows the free queue, closed or over the limit in red', () => {
  const { render } = require('../dist/ui/garlic_stats_view.js');
  const dom = new JSDOM('<div id="panel"></div>');
  const panel = dom.window.document.getElementById('panel');
  for (const priority of [null, { state: 'none' }, { state: 'expired', plan: 'monthly' }]) {
    render(panel, stats(LIVE), { language: 'en', now: NOW, priority });
    assert.equal(panel.querySelector('.gs-queue-title').textContent, 'Free queue');
    assert.deepEqual([...panel.querySelectorAll('.gs-tile-hero .gs-label')].map(node => node.textContent),
      ['Jobs waiting', 'Jobs running', 'Workers online', 'Users online now']);
    assert.deepEqual([...panel.querySelectorAll('.gs-tile-hero .gs-value')].map(node => node.textContent), ['123/500', '50', '30', '644']);
    assert.equal(panel.querySelector('.gs-hero-queue').classList.contains('gs-over'), true, 'closed by GarlicSaves: red');
    assert.match(panel.querySelector('.gs-hero-queue .gs-limit').textContent, /closed the free queue/);
    assert.match(panel.querySelector('.gs-queue-closed').textContent, /Closed for now/);
    assert.equal(panel.textContent.includes('Priority jobs'), false, 'no priority figures for a free user');
  }
  render(panel, stats(LIVE, { freeQueueClosed: false }), { language: 'en', now: NOW });
  assert.equal(panel.querySelector('.gs-hero-queue').classList.contains('gs-over'), false, 'open and under 500: normal');
  assert.equal(panel.querySelector('.gs-queue-closed'), null);
  const labels = [...panel.querySelectorAll('.gs-grid .gs-label')].map(node => node.textContent);
  for (const label of ['Jobs waiting in all queues', 'Saves per minute', 'Transfer key requests per minute', 'Save requests per minute'])
    assert.ok(labels.includes(label), label);
  assert.match(panel.textContent, /64\.6/);
  dom.window.close();
});

test('with the Priority Queue (monthly or 31 days) the panel shows that queue instead of XX/500, and back when it ends', () => {
  const { render } = require('../dist/ui/garlic_stats_view.js');
  const dom = new JSDOM('<div id="panel"></div>');
  const panel = dom.window.document.getElementById('panel');
  for (const plan of ['monthly', 'oneTime']) {
    render(panel, stats(LIVE), { language: 'en', now: NOW,
      priority: { state: 'active', plan, expiresAt: '2027-01-10T12:00:00Z', daysLeft: 31 } });
    assert.equal(panel.querySelector('.gs-queue-title').textContent, 'Your Priority Queue');
    assert.match(panel.querySelector('.gs-queue-priority').textContent, /Active until January 10, 2027/);
    assert.deepEqual([...panel.querySelectorAll('.gs-tile-hero .gs-label')].map(node => node.textContent),
      ['Priority jobs waiting', 'Priority jobs running', 'Workers online', 'Users online now']);
    assert.deepEqual([...panel.querySelectorAll('.gs-tile-hero .gs-value')].map(node => node.textContent), ['4', '3', '30', '644']);
    assert.equal(panel.querySelector('.gs-hero-queue'), null, 'no XX/500 for a member');
    assert.equal(panel.querySelector('.gs-over'), null, 'the closed free queue does not concern a member');
    assert.equal(panel.querySelector('.gs-queue-closed'), null);
  }
  render(panel, stats(LIVE), { language: 'en', now: NOW, priority: { state: 'expired', plan: 'oneTime' } });
  assert.equal(panel.querySelector('.gs-hero-queue .gs-value').textContent, '123/500', 'the free queue is back');
  dom.window.close();
});

test('the Priority Queue card tells the statistics panel each status it reads', async () => {
  const view = require('../dist/ui/priority_queue_view.js');
  const dom = new JSDOM('<section id="card"><div id="priorityBody"></div><p id="priorityStatus"></p><button id="priorityGetBtn"></button><button id="priorityManageBtn"></button><button id="priorityRefreshBtn"></button></section>');
  const seen = [];
  const status = { state: 'ok', username: 'player', membership: { state: 'active', plan: 'monthly', expiresAt: '2027-01-10T12:00:00Z' } };
  const control = view.wire(dom.window.document.getElementById('card'), { priorityStatus: async () => status, priorityOpen: async () => ({}) },
    { onStatus: value => seen.push(value) });
  await control.refresh();
  assert.deepEqual(seen, [status]);
  dom.window.close();
});

test('the free queue size sent by GarlicSaves replaces the built-in 500, both ways', () => {
  const { render } = require('../dist/ui/garlic_stats_view.js');
  const dom = new JSDOM('<div id="panel"></div>');
  const panel = dom.window.document.getElementById('panel');
  const queue = () => panel.querySelector('.gs-hero-queue');
  render(panel, stats(FULL, { queued: 300, freeQueueLimit: 200 }), { language: 'en', now: NOW });
  assert.equal(queue().querySelector('.gs-value').textContent, '300/200');
  assert.equal(queue().classList.contains('gs-over'), true, 'over the smaller queue');
  assert.equal(queue().dataset.limit, '200');
  render(panel, stats(FULL, { queued: 300, freeQueueLimit: 1000 }), { language: 'en', now: NOW });
  assert.equal(queue().querySelector('.gs-value').textContent, '300/1,000');
  assert.equal(queue().classList.contains('gs-over'), false);
  render(panel, stats(FULL, { queued: 300 }), { language: 'en', now: NOW });
  assert.equal(queue().querySelector('.gs-value').textContent, '300/500', 'nothing sent: 500');
  dom.window.close();
});
