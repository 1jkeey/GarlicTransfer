// The free-queue cards, their live status and the jailbroken PS5 assistant
// (electron/free_queue_view.js).
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { JSDOM } = require('jsdom');
const { checkLocalOracle } = require('../electron/local_oracle_check.cjs');

const html = fs.readFileSync(path.join(__dirname, '../electron/index.html'), 'utf8')
  .replace(/<script[^>]*><\/script>/g, '');

function page(api = {}) {
  const dom = new JSDOM(html, { pretendToBeVisual: true });
  dom.window.HTMLDialogElement.prototype.showModal = function () { this.open = true; };
  dom.window.HTMLDialogElement.prototype.close = function () { this.open = false; };
  const view = require('../electron/free_queue_view.js');
  return { dom, document: dom.window.document, view, api };
}

test('a closed and empty free queue is closed for the account, except for a Priority Queue member', () => {
  const { closedForAccount } = require('../electron/free_queue_view.js');
  assert.equal(closedForAccount({ freeQueueClosed: true, freeQueued: 0 }), true);
  assert.equal(closedForAccount({ freeQueueClosed: true, freeQueued: 0 }, true), false);
  assert.equal(closedForAccount({ freeQueueClosed: true, freeQueued: 312 }), false);
  assert.equal(closedForAccount({ error: 'offline' }), false);
});

test('the cards follow the closed or open state and the oracle choice, and their buttons open the right place', () => {
  const { dom, document, view } = page();
  try {
    const opened = [];
    for (const item of document.querySelectorAll('.nav-item')) item.addEventListener('click', () => opened.push(item.dataset.page));
    view.wire(document, {});
    const cards = [...document.querySelectorAll('[data-free-queue]')];
    assert.deepEqual(cards.map(card => card.id), ['freeQueueCardDownload', 'freeQueueCardUpload', 'freeQueueCardHelp']);
    assert.ok(cards.every(card => card.hidden));
    const at = '2026-12-14T18:42:05.000Z';
    document.dispatchEvent(new dom.window.CustomEvent('garlic-free-queue', { detail: { state: 'closed', closed: true, queued: 0, at } }));
    assert.ok(cards.every(card => !card.hidden));
    assert.ok(cards.every(card => card.dataset.state === 'closed' && card.classList.contains('guide-warning')));
    assert.ok(cards.every(card => !card.querySelector('[data-free-queue-when="closed"]').hidden && card.querySelector('[data-free-queue-when="open"]').hidden));
    const lines = [...document.querySelectorAll('[data-free-queue-status]')];
    assert.equal(lines.length, 4, 'three cards and the Help answer');
    assert.ok(lines.every(line => line.dataset.state === 'closed' && /^Closed right now \(checked at /.test(line.querySelector('.free-queue-status-value').textContent)));
    const remote = document.getElementById('useRemoteOracle');
    remote.checked = false;
    remote.dispatchEvent(new dom.window.Event('change'));
    assert.ok(cards.every(card => card.hidden), 'a jailbroken PS5 oracle does not need GarlicSaves');
    remote.checked = true;
    remote.dispatchEvent(new dom.window.Event('change'));
    cards[1].querySelector('[data-free-queue-action="help"]').click();
    assert.equal(document.getElementById('faqFreeQueue').open, true);
    cards[0].querySelector('[data-free-queue-action="local"]').click();
    assert.equal(document.getElementById('localOracleDialog').open, true);
    assert.deepEqual(opened, ['help', 'settings']);
    // The free queue opens again: the cards say so, live, until hidden.
    document.dispatchEvent(new dom.window.CustomEvent('garlic-free-queue', { detail: { state: 'open', closed: false, queued: 3, at } }));
    assert.ok(cards.every(card => !card.hidden && card.dataset.state === 'open' && card.classList.contains('free-queue-open')));
    assert.ok(cards.every(card => card.querySelector('[data-free-queue-when="closed"]').hidden && !card.querySelector('[data-free-queue-when="open"]').hidden));
    assert.ok(lines.every(line => line.dataset.state === 'open' && /^Open right now/.test(line.querySelector('.free-queue-status-value').textContent)));
    cards[0].querySelector('[data-free-queue-action="dismiss"]').click();
    assert.ok(cards.every(card => card.hidden));
    document.dispatchEvent(new dom.window.CustomEvent('garlic-free-queue', { detail: { state: 'open', closed: false, queued: 4, at } }));
    assert.ok(cards.every(card => card.hidden), 'hidden until the queue closes again');
    assert.match(document.querySelector('#faqFreeQueue [data-free-queue-status]').textContent, /Open right now/);
    // A full queue is not a closed one: no card, the line says it is full.
    document.dispatchEvent(new dom.window.CustomEvent('garlic-free-queue', { detail: { state: 'full', closed: false, queued: 480, at } }));
    assert.ok(cards.every(card => card.hidden));
    assert.match(lines[0].textContent, /Full right now, 480 jobs waiting/);
    // 15/12/2026: a full free queue closes for a cooldown and says when it reopens.
    document.dispatchEvent(new dom.window.CustomEvent('garlic-free-queue', { detail: { state: 'full', closed: false, queued: 192, reopenIn: 540, at } }));
    assert.match(lines[0].textContent, /Full right now, 192 jobs waiting; it reopens in about 9 min/);
  } finally {
    dom.window.close();
  }
});

test('the assistant switches to the tested PS5 only after its keys answer', async () => {
  const { dom, document, view } = page();
  try {
    let result = { ok: false, host: '192.168.1.30', steps: [{ id: 'helper', state: 'fail', detail: 'Could not connect to the PS5 payload listener' }, { id: 'keys', state: 'skip' }, { id: 'saves', state: 'skip' }] };
    const asked = [];
    let saved = 0;
    document.getElementById('settingsSave').addEventListener('click', () => saved++);
    const assistant = view.wireAssistant(document, { localOracleTest: async host => { asked.push(host); return result; } });
    assistant.show();
    const input = document.getElementById('localOracleHost');
    input.value = '192.168.1.30';
    document.getElementById('localOracleTestBtn').click();
    await new Promise(resolve => setTimeout(resolve, 0));
    assert.equal(document.getElementById('localOracleUseBtn').disabled, true);
    assert.equal(document.querySelectorAll('#localOracleResults li').length, 3);
    result = { ok: true, host: '192.168.1.30', steps: [{ id: 'helper', state: 'ok' }, { id: 'keys', state: 'ok' }, { id: 'saves', state: 'ok' }] };
    document.getElementById('localOracleTestBtn').click();
    await new Promise(resolve => setTimeout(resolve, 0));
    const use = document.getElementById('localOracleUseBtn');
    assert.equal(use.disabled, false);
    use.click();
    assert.equal(document.getElementById('oracleHost').value, '192.168.1.30');
    assert.equal(document.getElementById('useRemoteOracle').checked, false);
    assert.equal(saved, 1);
    assert.equal(document.getElementById('localOracleDialog').open, false);
    assert.deepEqual(asked, ['192.168.1.30', '192.168.1.30']);
  } finally {
    dom.window.close();
  }
});

test('the PS5 test sends the helper first and reports each service', async () => {
  const calls = [];
  const ok = await checkLocalOracle(' 192.168.1.30 ', {
    ensureTransfer: async (host, port) => { calls.push(`transfer ${host}:${port}`); },
    ensureSave: async host => { calls.push(`save ${host}`); },
    probe: async () => 40,
  });
  assert.equal(ok.ok, true);
  assert.deepEqual(ok.steps.map(step => `${step.id} ${step.state}`), ['helper ok', 'keys ok', 'saves ok']);
  assert.deepEqual(calls, ['transfer 192.168.1.30:9022', 'save 192.168.1.30']);
  const down = await checkLocalOracle('192.168.1.30', { ensureTransfer: async () => { throw new Error('no listener'); }, ensureSave: async () => {} });
  assert.equal(down.ok, false);
  assert.deepEqual(down.steps.map(step => step.state), ['fail', 'skip', 'skip']);
  const noSave = await checkLocalOracle('192.168.1.30', { ensureTransfer: async () => {}, ensureSave: async () => { throw new Error('9023 closed'); }, probe: async () => 40 });
  assert.equal(noSave.ok, true, 'transfers only need the keys');
  await assert.rejects(checkLocalOracle('my-ps5', { ensureTransfer: async () => {}, ensureSave: async () => {} }), /IPv4 address/);
});
