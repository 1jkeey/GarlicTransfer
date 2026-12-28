// The statistics of GarlicSaves as the backend gives them to the page
// (src-tauri/core/src/garlic.rs, parse_stats).
const NOW = Date.UTC(2026, 11, 6, 12, 0, 0);

const FULL = {
  queued: 6,
  workersOnline: 4,
  onlineNow: 37,
  freeQueued: null,
  freeQueueLimit: null,
  freeRunning: null,
  freeQueueClosed: null,
  freeQueueCooldown: false,
  freeQueueReopenIn: 0,
  priorityQueued: null,
  priorityRunning: null,
  successRate: '97.6%',
  updated: '2026-12-06T11:58:30.000Z',
  fresh: true,
  level: 'busy',
  details: {
    totalUsers: 12840,
    usersPerDay: 142.6,
    weeklyActive: 2210,
    weeklyJobs: 18311,
    totals: { done: 401233, failed: 9817, total: 411050, perMinute: 3.6, rate: '97.6%', keysPerMinute: null, savesPerMinute: null },
    operations: [
      { operation: 'ppr_derive', done: 200000, failed: 5000, total: 205000, rate: '97.6%' },
      { operation: 'decrypt', done: 120000, failed: 2100, total: 122100, rate: '98.3%' }
    ]
  }
};

// December 2026: both queues, and the requests per minute.
const LIVE = {
  queued: 177,
  workersOnline: 30,
  onlineNow: 644,
  freeQueued: 123,
  freeQueueLimit: null,
  freeRunning: 50,
  freeQueueClosed: true,
  freeQueueCooldown: false,
  freeQueueReopenIn: 0,
  priorityQueued: 4,
  priorityRunning: 3,
  successRate: '97%',
  updated: '2026-12-06T11:59:40.000Z',
  fresh: true,
  level: 'busy',
  details: {
    totalUsers: 93517,
    usersPerDay: 5737.3,
    weeklyActive: 40161,
    weeklyJobs: 1131438,
    totals: { done: 1919472, failed: 58831, total: 1984595, perMinute: 53.1, rate: '97%', keysPerMinute: 64.6, savesPerMinute: 66.3 },
    operations: [ { operation: 'ppr_derive', done: 1045666, failed: 5114, total: 1050896, rate: '99%' } ]
  }
};

const stats = (base, changes = {}) => ({ ...base, ...changes });

module.exports = { NOW, FULL, LIVE, stats };
