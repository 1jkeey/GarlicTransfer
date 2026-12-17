'use strict';

// Library filters and Account ID search, Send one by one (upload queue) and
// the network check in five steps.
const test = require('node:test');
const assert = require('node:assert/strict');
const filters = require('../electron/library_filters.js');
const queue = require('../electron/upload_queue.js');
const network = require('../electron/network_check.cjs');

const MIB = 1024 * 1024;
const save = (title, size, modifiedAt, name = title) => ({ entry: { title, name, files: [{ file: 'sdimg_x', size, modifiedAt }] }, file: { file: 'sdimg_x', size, modifiedAt } });

test('Library filters: platform and size filters, then the sort, keep equal saves in their order', () => {
  const saves = [save('PPSA01325', 2 * MIB, 300, 'Zelda'), save('CUSA00001', 512, 100, 'Bloodborne'), save('PPSA00002', 200 * MIB, 200, 'Astro')];
  const titles = list => list.map(item => item.entry.title);
  assert.deepEqual(titles(filters.apply(saves, { platform: 'ps4' })), ['CUSA00001']);
  assert.deepEqual(titles(filters.apply(saves, { size: 'medium' })), ['PPSA01325']);
  assert.deepEqual(titles(filters.apply(saves, { size: 'large', platform: 'ps5' })), ['PPSA00002']);
  assert.deepEqual(titles(filters.apply(saves, { sort: 'newest' })), ['PPSA01325', 'PPSA00002', 'CUSA00001']);
  assert.deepEqual(titles(filters.apply(saves, { sort: 'oldest' })), ['CUSA00001', 'PPSA00002', 'PPSA01325']);
  assert.deepEqual(titles(filters.apply(saves, { sort: 'name' })), ['PPSA00002', 'CUSA00001', 'PPSA01325']);
  assert.deepEqual(titles(filters.apply(saves, { sort: 'largest' })), ['PPSA00002', 'PPSA01325', 'CUSA00001']);
  assert.deepEqual(filters.apply(saves, { platform: 'xbox', size: 'huge', sort: 'random' }), saves, 'unknown choices are the defaults');
  assert.equal(filters.active({ sort: 'newest' }), false);
  assert.equal(filters.active({ platform: 'ps5' }), true);
});

test('Library filters: the choices are kept, and the search finds an Account ID', () => {
  const data = new Map();
  const storage = { getItem: key => data.get(key) ?? null, setItem: (key, value) => data.set(key, value) };
  filters.save({ platform: 'ps4', size: 'small', sort: 'name' }, storage);
  assert.deepEqual(filters.read(storage), { platform: 'ps4', size: 'small', sort: 'name' });
  const { matches } = require('../electron/download_search.js');
  assert.ok(matches({ title: 'PPSA01325', accountId: '0123456789abcdef', files: [] }, '89ABCDEF'));
});

test('Upload queue: a queue sends one save per transfer, goes on after an error and sums up', () => {
  const base = { userId: '11223344', storage: true, uploadKind: 'save', entryIds: [1, 2, 3] };
  const item = queue.create({ base, entryIds: [1, 2, 3], saves: [{ id: 1, title: 'PPSA00001' }, { id: 2, title: 'PPSA00002' }, { id: 3, title: 'CUSA00003' }], id: 'qtest' });
  const first = queue.request(item, 0);
  assert.deepEqual([first.entryIds, first.historyTitles, first.historyQueue, first.storage], [[1], ['PPSA00001'], { id: 'qtest', index: 1, size: 3 }, true]);
  queue.record(item, 'error', 'PS5 error');
  assert.equal(queue.next(item), 1);
  queue.request(item, 1); queue.record(item, 'done');
  queue.request(item, 2); queue.record(item, 'done');
  assert.equal(queue.next(item), null);
  assert.deepEqual(queue.summary(item), { done: 2, failed: 1, left: 0 });
});

test('Upload queue: History groups the transfers of a queue where the first one was', () => {
  const entries = [{ kind: 'download' }, { kind: 'upload', queue: { id: 'q1', index: 2, size: 2 } }, { kind: 'upload' }, { kind: 'upload', queue: { id: 'q1', index: 1, size: 2 } }];
  const grouped = queue.groupHistory(entries);
  assert.equal(grouped.length, 3);
  assert.deepEqual(grouped[1].queue, { id: 'q1', size: 2 });
  assert.equal(grouped[1].entries.length, 2);
});

test('Network check: busy ports fail, ports needing rights are information, a running transfer skips them', () => {
  const ports = state => [{ port: 1004, protocol: 'tcp', state }, { port: 1006, protocol: 'udp', state: 'free' }];
  assert.equal(network.portChecks(ports('busy'))[0].state, 'fail');
  assert.match(network.portChecks(ports('busy'))[0].title, /TCP 1004/);
  assert.equal(network.portChecks(ports('denied'))[0].state, 'info');
  assert.equal(network.portChecks(ports('free'))[0].state, 'ok');
  assert.equal(network.portChecks(ports('busy'), { transferRunning: true })[0].state, 'info');
});

test('Network check: a port another program holds is busy', async () => {
  const net = require('node:net');
  const server = net.createServer();
  await new Promise(resolve => server.listen(0, '0.0.0.0', resolve));
  try {
    assert.equal(await network.portState(server.address().port, 'tcp'), 'busy');
  } finally {
    server.close();
  }
});

test('Network check: five steps, each with its worst state and its action', () => {
  const results = [
    ...network.cardChecks([{ name: 'Wi-Fi', address: '192.168.1.10', netmask: '255.255.255.0', family: 4, virtual: false },
      { name: 'NordLynx', address: '10.5.0.2', netmask: '255.255.255.0', family: 4, virtual: true }], { ps5: '192.168.1.20' }),
    { id: 'blocked', state: 'fail', title: 'Windows blocks the app', fix: 'repair' },
    ...network.portChecks([{ port: 1004, protocol: 'tcp', state: 'free' }]),
    ...network.ipv6Checks({ eth0: [{ family: 'IPv6', address: 'fe80::1', internal: false }] }),
  ];
  const steps = network.steps(results, { platform: 'win32' });
  assert.deepEqual(steps.map(step => step.id), ['network', 'firewall', 'ports', 'ipv6', 'vpn']);
  assert.deepEqual(steps.map(step => step.state), ['ok', 'fail', 'ok', 'ok', 'warn']);
  assert.deepEqual(steps.map(step => step.action), ['', 'repair', '', '', 'vpn-settings']);
  assert.equal(network.steps([], { platform: 'linux' })[1].state, 'skip');
});
