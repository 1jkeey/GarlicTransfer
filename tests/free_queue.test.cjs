// Telling a closed GarlicSaves free queue from a full one (electron/free_queue.cjs).
const test = require('node:test');
const assert = require('node:assert/strict');
const { closedMessage, closedFromStats, freeQueueState, createFreeQueueGate, CLOSED, FULL, fullMessage, dailyLimitMessage } = require('../electron/free_queue.cjs');

test('a daily-limit answer is told apart from a busy queue', () => {
  for (const text of ['Daily limit reached (50 jobs per day).', 'You have reached your free job limit for today.',
    'Free quota per day exceeded', 'limit: 50 jobs per 24h']) assert.ok(dailyLimitMessage(text), text);
  for (const text of ['Free submissions are closed', 'queue is full', 'Too many requests', '', null]) assert.ok(!dailyLimitMessage(text), String(text));
});

test('a closed-queue message is told apart from a full or busy queue', () => {
  for (const text of [
    'The free queue is suspended until further notice.',
    'Free queue suspended',
    'GarlicSaves returned HTTP 403: free jobs are paused for now',
    'Free submissions are disabled at this time.',
    'Priority members only',
    'This queue is only for supporters.',
  ]) assert.equal(closedMessage(text), true, text);
  for (const text of [
    'Free submissions are closed until volunteer workers clear the queue. Current free queue: 29.',
    'HTTP 429: Too many requests',
    'HTTP 503: Service Unavailable',
    'The operation was aborted due to timeout',
    '',
    undefined,
  ]) assert.equal(closedMessage(text), false, String(text));
});

test('a full free queue in its cooldown is not read as closed, even when it says priority only (#112)', () => {
  for (const text of [
    'The free queue is full. Priority members only until it reopens in 6 minutes.',
    'Free queue is in cooldown (priority only). Try again in 5 minutes.',
    'Free queue is full (500 jobs). Wait until the queue drops below 500 or use Priority.',
    'The free queue reopens in 3 minutes; priority members only until then.',
  ]) {
    assert.equal(fullMessage(text), true, text);
    assert.equal(closedMessage(text), false, text);
  }
  assert.equal(fullMessage('Priority members only'), false);
  assert.match(FULL, /reopens by itself/);
  assert.notEqual(FULL, CLOSED);
  // Statistics during the cooldown: closed, maybe empty, but reopening.
  assert.equal(freeQueueState({ freeQueueClosed: true, freeQueued: 0, freeQueueCooldown: true }), 'full');
  assert.equal(freeQueueState({ freeQueueClosed: true, freeQueued: 0, freeQueueReopenIn: 240 }), 'full');
  assert.equal(closedFromStats({ freeQueueClosed: true, freeQueued: 0, freeQueueCooldown: true }), false);
});

test('the free queue is open, closed, full or unknown', () => {
  assert.equal(freeQueueState({ freeQueueClosed: false, freeQueued: 12 }), 'open');
  assert.equal(freeQueueState({ freeQueueClosed: true, freeQueued: 0 }), 'closed');
  assert.equal(freeQueueState({ freeQueueClosed: true, freeQueued: 480 }), 'full');
  assert.equal(freeQueueState({ error: 'offline' }), 'unknown');
  assert.equal(freeQueueState(null), 'unknown');
});

test('only a closed and empty free queue counts as closed', () => {
  assert.equal(closedFromStats({ freeQueueClosed: true, freeQueued: 0 }), true);
  assert.equal(closedFromStats({ freeQueueClosed: true, freeQueued: 480 }), false);
  assert.equal(closedFromStats({ freeQueueClosed: false, freeQueued: 0 }), false);
  assert.equal(closedFromStats({ freeQueueClosed: null, freeQueued: null }), false);
  assert.equal(closedFromStats(null), false);
});

test('the gate never stops a Priority Queue member, and lets everything else go on a reading problem', async () => {
  const closed = async () => ({ freeQueueClosed: true, freeQueued: 0 });
  const member = async () => ({ state: 'ok', membership: { state: 'active' } });
  const free = async () => ({ state: 'ok', membership: { state: 'none' } });
  assert.deepEqual(await createFreeQueueGate({ readStats: closed, readPriority: free }).check(), { closed: true, reason: 'stats' });
  assert.equal((await createFreeQueueGate({ readStats: closed, readPriority: member }).check()).closed, false);
  assert.equal((await createFreeQueueGate({ readStats: async () => { throw new Error('offline'); }, readPriority: free }).check()).closed, false);
  assert.equal((await createFreeQueueGate({ readStats: () => new Promise(() => {}), readPriority: free, timeoutMs: 20 }).check()).closed, false);
  assert.equal((await createFreeQueueGate({ readStats: closed, readPriority: async () => ({ state: 'unavailable' }) }).check()).closed, true);
  assert.match(CLOSED, /closed its free queue.*Priority Queue subscription or a jailbroken PS5/);
});
