const test = require('node:test');
const assert = require('node:assert/strict');
const { JSDOM } = require('jsdom');
const { createTree } = require('../dist/ui/cmp_skin.js');

// Function = Test Tree
function treeFixture(t) {
  const dom = new JSDOM('<div id="tree"></div>');
  t.after(() => dom.window.close());
  const container = dom.window.document.getElementById('tree');
  return { container, tree: createTree(container), document: dom.window.document };
}

// Function = Test Entry
function entry(file) {
  return { id: 1, owner: 'owner', title: 'PPSA12345', files: [{ file: 'SAVE', path: '/SAVE', size: 0x600000, ...file }] };
}

test('file dates appear immediately before size with local modified-time labels', t => {
  const { container, tree } = treeFixture(t), modifiedAt = Date.UTC(2026, 5, 17, 14, 25, 36);
  tree.render({ entries: [entry({ modifiedAt })] });
  const row = container.querySelector('.cmp-file'), date = row.querySelector('.cmp-file-date');
  assert.equal(date.tagName, 'TIME');
  assert.equal(date.textContent, new Date(modifiedAt).toLocaleString());
  assert.equal(date.dateTime, '2026-06-17T14:25:36.000Z');
  assert.match(date.title, /Date modified \(local file\)/);
  assert.match(date.title, /download time/i);
  assert.match(date.getAttribute('aria-label'), /Date modified \(local file\)/);
  assert.equal(date.nextElementSibling.className, 'cmp-tree-meta cmp-file-size');
  assert.equal(date.nextElementSibling.textContent, '6.0 MiB');
  assert.equal(date.previousElementSibling.className, 'cmp-file-open');
});

test('missing and invalid file dates remain unknown instead of inventing an epoch', t => {
  const { container, tree } = treeFixture(t);
  for (const modifiedAt of [undefined, null, '', 'invalid', Number.NaN, Infinity, 8.64e15 + 1]) {
    tree.render({ entries: [entry({ modifiedAt })] });
    const date = container.querySelector('.cmp-file-date');
    assert.equal(date.textContent, '—');
    assert.equal(date.getAttribute('datetime'), null);
    assert.match(date.title, /unavailable/i);
  }
});

test('timestamp-only refresh updates the date and preserves branch state and size', t => {
  const { container, tree } = treeFixture(t), save = entry({ modifiedAt: Date.UTC(2024, 0, 1) });
  tree.render({ entries: [save] });
  const game = container.querySelector('[data-tree-branch="g:owner:PPSA12345"]');
  game.open = false;
  container.scrollTop = 95;
  const oldDate = container.querySelector('.cmp-file-date');
  save.files[0].modifiedAt = Date.UTC(2025, 1, 2, 3, 4, 5);
  tree.render({ entries: [save] });
  const date = container.querySelector('.cmp-file-date');
  assert.notEqual(date, oldDate);
  assert.equal(date.dateTime, '2025-02-02T03:04:05.000Z');
  assert.equal(container.querySelector('[data-tree-branch="g:owner:PPSA12345"]').open, false);
  assert.equal(container.scrollTop, 95);
  assert.equal(container.querySelector('.cmp-file-size').textContent, '6.0 MiB');
});

test('ZIP rows describe the archive filesystem date', t => {
  const { container, tree } = treeFixture(t);
  tree.render({ entries: [entry({ file: 'save.zip', archive: true, modifiedAt: Date.UTC(2026, 1, 3) })] });
  assert.match(container.querySelector('.cmp-file-date').title, /Archive modified \(local file\)/);
});
