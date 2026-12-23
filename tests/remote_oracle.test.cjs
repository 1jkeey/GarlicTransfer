const test = require('node:test');
const assert = require('node:assert/strict');
const http = require('node:http');
const net = require('node:net');
const { startRemoteOracle, stopRemoteOracle } = require('../electron/remote_oracle.cjs');

test('remote oracle submits and reads a job with its read token', async t => {
  const requests = [];
  const result = {
    key1: '11'.repeat(16), key2: '22'.repeat(16), nonce1: '33'.repeat(4), nonce2: '44'.repeat(4),
  };
  const server = http.createServer((request, response) => {
    requests.push({ method: request.method, url: request.url, jobToken: request.headers['x-job-token'] });
    request.resume();
    request.on('end', () => {
      response.setHeader('Content-Type', 'application/json');
      if (request.method === 'POST') response.end(JSON.stringify({ job_id: 'ppr-job', job_token: 'read-secret' }));
      else if (request.url.endsWith('/result')) response.end(JSON.stringify(result));
      else response.end(JSON.stringify({ status: 'done', logs: [] }));
    });
  });
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const logs = [];
  const relay = await startRemoteOracle({
    serverUrl: `http://127.0.0.1:${server.address().port}`, workerKey: 'worker-key', onLog: message => logs.push(message),
  });
  t.after(() => {
    stopRemoteOracle(relay);
    server.closeAllConnections();
    server.close();
  });
  const socket = net.createConnection({ host: '127.0.0.1', port: relay.port });
  const chunks = [];
  socket.on('data', chunk => chunks.push(chunk));
  socket.write(Buffer.alloc(32, 7));
  await new Promise((resolve, reject) => {
    socket.once('end', resolve);
    socket.once('error', reject);
  });
  assert.equal(Buffer.concat(chunks).toString('hex'), '11'.repeat(16) + '22'.repeat(16) + '33'.repeat(4) + '44'.repeat(4), logs.join('\n'));
  assert.equal(requests.length, 3);
  assert.deepEqual(requests.slice(1).map(request => request.jobToken), ['read-secret', 'read-secret']);
});


test('remote oracle emits each worker log once across status polls', async t => {
  const result = {
    key1: '11'.repeat(16), key2: '22'.repeat(16), nonce1: '33'.repeat(4), nonce2: '44'.repeat(4),
  };
  let statusPolls = 0;
  const server = http.createServer((request, response) => {
    request.resume();
    request.on('end', () => {
      response.setHeader('Content-Type', 'application/json');
      if (request.method === 'POST') {
        response.end(JSON.stringify({ job_id: 'ppr-job', job_token: 'read-secret' }));
      } else if (request.url.endsWith('/result')) {
        response.end(JSON.stringify(result));
      } else {
        statusPolls++;
        const done = statusPolls > 1;
        response.end(JSON.stringify({
          status: done ? 'done' : 'queued',
          queue_position: done ? 0 : 3,
          queue_total: done ? 0 : 9,
          logs: done
            ? [{ msg: 'Deriving PPR with GarlicSaves' }, { msg: 'PPR derivation complete' }]
            : [{ msg: 'Deriving PPR with GarlicSaves' }],
        }));
      }
    });
  });
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const logs = [];
  const relay = await startRemoteOracle({
    serverUrl: `http://127.0.0.1:${server.address().port}`, workerKey: 'worker-key', onLog: message => logs.push(message),
  });
  t.after(() => {
    stopRemoteOracle(relay);
    server.closeAllConnections();
    server.close();
  });
  const socket = net.createConnection({ host: '127.0.0.1', port: relay.port });
  socket.on('data', () => {});
  socket.write(Buffer.alloc(32, 7));
  await new Promise((resolve, reject) => {
    socket.once('end', resolve);
    socket.once('error', reject);
  });
  assert.equal(logs.filter(message => message.includes('Deriving PPR with GarlicSaves')).length, 1, logs.join('\n'));
  assert.equal(logs.filter(message => message.includes('PPR derivation complete')).length, 1, logs.join('\n'));
  assert.equal(logs.filter(message => message.includes('Queue position 3 of 9')).length, 1, logs.join('\n'));
});

test('remote oracle says plainly when GarlicSaves has closed its free queue', async t => {
  const server = http.createServer((request, response) => {
    request.resume();
    request.on('end', () => {
      response.statusCode = 429;
      response.setHeader('Content-Type', 'application/json');
      response.end(JSON.stringify({ error: 'The free queue is suspended until further notice. Paid services remain operational.' }));
    });
  });
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const logs = [];
  const relay = await startRemoteOracle({
    serverUrl: `http://127.0.0.1:${server.address().port}`, workerKey: 'worker-key', onLog: message => logs.push(message),
  });
  t.after(() => {
    stopRemoteOracle(relay);
    server.closeAllConnections();
    server.close();
  });
  const socket = net.createConnection({ host: '127.0.0.1', port: relay.port });
  socket.on('error', () => {});
  socket.write(Buffer.alloc(32, 7));
  await new Promise(resolve => socket.once('close', resolve));
  assert.match(logs.join('\n'), /\[oracle\] GarlicSaves has closed its free queue until further notice\. Transfers need a Priority Queue subscription or a jailbroken PS5/);
});
// 15/12/2026: the free queue is back with 50 jobs a day per user.
test('remote oracle stops at once when the free jobs of the day are used', async t => {
  const server = http.createServer((request, response) => {
    request.resume();
    request.on('end', () => {
      response.statusCode = 429;
      response.setHeader('Content-Type', 'application/json');
      response.end(JSON.stringify({ error: 'Daily limit reached: 50 jobs per day.' }));
    });
  });
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const logs = [];
  const relay = await startRemoteOracle({
    serverUrl: `http://127.0.0.1:${server.address().port}`, workerKey: 'worker-key', onLog: message => logs.push(message),
  });
  t.after(() => {
    stopRemoteOracle(relay);
    server.closeAllConnections();
    server.close();
  });
  const socket = net.createConnection({ host: '127.0.0.1', port: relay.port });
  socket.on('error', () => {});
  socket.write(Buffer.alloc(32, 7));
  await new Promise(resolve => socket.once('close', resolve));
  assert.match(logs.join('\n'), /\[oracle\] You have used your free GarlicSaves jobs for today \(50 a day per user\)/);
});


test('pairing preserves the local relay host and port in the original options', () => {
  const fs = require('node:fs');
  const source = fs.readFileSync(require.resolve('../electron/main.cjs'), 'utf8');
  assert.match(source, /await ensureOracle\(Object\.assign\(options, \{ oracleWaitMs: pairWaitSeconds\(options\) \* 1000 \}\), session\)/);
  assert.doesNotMatch(source, /await ensureOracle\(\{ \.\.\.options, oracleWaitMs:/);
});

// GarlicSaves that does not answer, or answers an error page, is asked again
// instead of using up the pairing window.
const KEYS = { key1: '11'.repeat(16), key2: '22'.repeat(16), nonce1: '33'.repeat(4), nonce2: '44'.repeat(4) };

async function relayAgainst(t, handler, options = {}) {
  const server = http.createServer(handler);
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  const logs = [];
  const relay = await startRemoteOracle({
    serverUrl: `http://127.0.0.1:${server.address().port}`, workerKey: 'worker-key', onLog: message => logs.push(message),
    timing: { submitTimeoutMs: 300, requestTimeoutMs: 300, pauseMs: 50 }, ...options,
  });
  t.after(() => {
    stopRemoteOracle(relay);
    server.closeAllConnections();
    server.close();
  });
  return { relay, logs };
}

function askKeys(relay) {
  const socket = net.createConnection({ host: '127.0.0.1', port: relay.port });
  const chunks = [];
  socket.on('data', chunk => chunks.push(chunk));
  socket.write(Buffer.alloc(32, 7));
  const done = new Promise(resolve => socket.once('close', () => resolve(Buffer.concat(chunks))));
  return { socket, done };
}

test('remote oracle asks again when the job submission does not answer, with the same idempotency key', async t => {
  const keys = [];
  const { relay, logs } = await relayAgainst(t, (request, response) => {
    request.resume();
    request.on('end', () => {
      if (request.method === 'POST') {
        keys.push(request.headers['idempotency-key']);
        if (keys.length === 1) return; // hangs: the relay gives up on it
        response.end(JSON.stringify({ job_id: 'ppr-job', job_token: 'read-secret' }));
      } else if (request.url.endsWith('/result')) response.end(JSON.stringify(KEYS));
      else response.end(JSON.stringify({ status: 'done', logs: [] }));
    });
  });
  const keysOut = await askKeys(relay).done;
  assert.equal(keysOut.length, 40, logs.join('\n'));
  assert.equal(keys.length, 2);
  assert.equal(keys[0], keys[1]);
  assert.ok(logs.some(line => /job submission: no answer, trying again/.test(line)), logs.join('\n'));
  assert.ok(logs.includes('[oracle] asking GarlicSaves for the PPR keys'));
});

test('remote oracle reads past an HTML error page from GarlicSaves', async t => {
  let polls = 0;
  const { relay, logs } = await relayAgainst(t, (request, response) => {
    request.resume();
    request.on('end', () => {
      if (request.method === 'POST') return response.end(JSON.stringify({ job_id: 'ppr-job', job_token: 'read-secret' }));
      if (request.url.endsWith('/result')) return response.end(JSON.stringify(KEYS));
      polls++;
      if (polls === 1) {
        response.statusCode = 502;
        return response.end('<html><body><h1>502 Bad Gateway</h1></body></html>');
      }
      response.end(JSON.stringify({ status: 'done', logs: [] }));
    });
  });
  const keysOut = await askKeys(relay).done;
  assert.equal(keysOut.length, 40, logs.join('\n'));
  assert.ok(logs.some(line => /job status: (?:error page|HTTP 502), trying again/.test(line)), logs.join('\n'));
});

test('remote oracle stops asking GarlicSaves once the pairing ends', async t => {
  let polls = 0;
  const { relay } = await relayAgainst(t, (request, response) => {
    request.resume();
    request.on('end', () => {
      if (request.method === 'POST') return response.end(JSON.stringify({ job_id: 'ppr-job', job_token: 'read-secret' }));
      polls++;
      response.end(JSON.stringify({ status: 'queued', queue_position: 9, queue_total: 9, logs: [] }));
    });
  });
  const { done } = askKeys(relay);
  await new Promise(resolve => setTimeout(resolve, 2500));
  // The app stops the relay when the pairing ends.
  stopRemoteOracle(relay);
  await done;
  const seen = polls;
  await new Promise(resolve => setTimeout(resolve, 2500));
  assert.ok(seen >= 1);
  assert.ok(polls <= seen + 1, `still polling: ${seen} then ${polls}`);
});

test('a full free queue is logged as full with GarlicSaves\' own words, not as closed (#112)', async t => {
  const { FULL } = require('../electron/free_queue.cjs');
  const { relay, logs } = await relayAgainst(t, (request, response) => {
    request.resume();
    request.on('end', () => {
      response.statusCode = 429;
      response.end(JSON.stringify({ error: 'The free queue is full. Priority members only until it reopens in 6 minutes.' }));
    });
  });
  await askKeys(relay).done;
  assert.ok(logs.includes(`[oracle] ${FULL}`), logs.join('\n'));
  assert.ok(logs.some(line => line.startsWith('[oracle] GarlicSaves said: The free queue is full.')), logs.join('\n'));
  assert.ok(!logs.some(line => /until further notice/.test(line)), logs.join('\n'));
});

test('a refusal is reported once, so pairing can stop on the ones that last', async t => {
  const failures = [];
  const { relay } = await relayAgainst(t, (request, response) => {
    request.resume();
    request.on('end', () => {
      response.statusCode = 429;
      response.end(JSON.stringify({ error: 'Daily limit reached: 50 jobs per day.' }));
    });
  }, { onFailure: error => failures.push(error.code) });
  await askKeys(relay).done;
  assert.deepEqual(failures, ['FREE_DAILY_LIMIT']);
});
