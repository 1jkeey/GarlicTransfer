const net = require('node:net');
const { randomUUID } = require('node:crypto');
const { fetchRemote } = require('./proxy.cjs');
const { CLOSED, closedMessage, FULL, fullMessage, DAILY_LIMIT, dailyLimitMessage } = require('./free_queue.cjs');

function apiBase(serverUrl) {
  return serverUrl.replace(/\/+$/, '');
}

// A GarlicSaves request that does not answer is stopped and tried again, so
// one stuck request cannot use up the whole pairing window. A job submission
// can be slow while GarlicSaves is busy.
const REQUEST_TIMEOUT_MS = 30000;
const SUBMIT_TIMEOUT_MS = 60000;
// Rate limit, server or gateway trouble: worth another try.
const TRANSIENT_STATUS = new Set([429, 500, 502, 503, 504]);
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

async function responseJson(response) {
  const text = await response.text();
  try {
    return JSON.parse(text);
  } catch {
    // An HTML error page from a proxy in front of GarlicSaves: one short line.
    const error = new Error(`HTOS returned a non-JSON response (${response.status}): ${text.replace(/<[^>]*>/g, ' ').replace(/\s+/g, ' ').trim().slice(0, 120)}`);
    error.transient = true;
    throw error;
  }
}

// Function = Request Json
// One GarlicSaves request with a timeout, repeated on a timeout, a network
// error, a non-JSON page or a transient status until `deadline`, with a
// growing pause. Returns { response, data }; any other answer is returned as
// it is for the caller to judge.
async function requestJson(url, options, proxyUrl, { deadline, label, onLog = () => {}, timeoutMs = REQUEST_TIMEOUT_MS,
  isCancelled = () => false, pauseMs = 2000 } = {}) {
  for (let attempt = 1; ; attempt++) {
    let response;
    let data;
    let failure;
    try {
      response = await fetchRemote(url, { ...options, signal: AbortSignal.timeout(timeoutMs) }, proxyUrl);
      data = await responseJson(response);
    } catch (error) {
      failure = error;
    }
    if (!failure && !TRANSIENT_STATUS.has(response.status)) return { response, data };
    if (!failure && (closedMessage(data?.error) || fullMessage(data?.error) || dailyLimitMessage(data?.error))) return { response, data };
    const pause = Math.min(pauseMs * attempt, 15000);
    if (isCancelled()) throw failure || new Error(`GarlicSaves ${label}: cancelled`);
    if (Date.now() + pause >= deadline) {
      if (failure?.name === 'TimeoutError') throw new Error(`GarlicSaves did not answer the ${label} in time`);
      if (failure) throw failure;
      return { response, data };
    }
    const reason = failure ? (failure.name === 'TimeoutError' ? 'no answer' : (failure.transient ? 'error page' : 'network error'))
      : `HTTP ${response.status}`;
    onLog(`[oracle] GarlicSaves ${label}: ${reason}, trying again in ${Math.round(pause / 1000)} s`);
    await sleep(pause);
  }
}

async function submitDerivation(serverUrl, workerKey, clientValue, serverValue, proxyUrl, retry = {}) {
  const form = new FormData();
  form.append('operation', 'ppr_derive');
  form.append('client_value', clientValue);
  form.append('server_value', serverValue);
  // A submission that timed out may still have created the job: the same key
  // lets GarlicSaves return that job instead of queueing a second one.
  const headers = { 'X-Worker-Key': workerKey, 'Idempotency-Key': retry.requestId || randomUUID() };
  const { response, data } = await requestJson(`${apiBase(serverUrl)}/api/v1/jobs`, {
    method: 'POST',
    headers,
    body: form,
  }, proxyUrl, { ...retry, label: 'job submission', timeoutMs: retry.submitTimeoutMs || SUBMIT_TIMEOUT_MS });
  if (!response.ok) {
    // A full free queue reopens by itself in a few minutes (#112).
    if (fullMessage(data.error)) throw Object.assign(new Error(FULL), { code: 'FREE_QUEUE_FULL', detail: data.error });
    // A closed free queue does not open again in a few seconds: say so plainly.
    if (closedMessage(data.error)) throw Object.assign(new Error(CLOSED), { code: 'FREE_QUEUE_CLOSED', detail: data.error });
    // The free jobs of the day are used: nothing opens again before tomorrow.
    if (dailyLimitMessage(data.error)) throw Object.assign(new Error(DAILY_LIMIT), { code: 'FREE_DAILY_LIMIT', detail: data.error });
    throw new Error(data.error || `HTOS rejected the derivation (${response.status})`);
  }
  if (!data.job_id) throw new Error('HTOS did not return a job ID');
  return { jobId: data.job_id, jobToken: data.job_token || '' };
}

async function derivationResult(serverUrl, workerKey, jobId, jobToken, onLog, proxyUrl, waitMs = 600000, retry = {}) {
  const deadline = retry.deadline || Date.now() + waitMs;
  const isCancelled = retry.isCancelled || (() => false);
  const headers = { 'X-Worker-Key': workerKey, 'X-Job-Token': jobToken };
  const request = { deadline, onLog, isCancelled, pauseMs: retry.pauseMs, timeoutMs: retry.requestTimeoutMs || REQUEST_TIMEOUT_MS };
  let logCount = 0;
  let queuePosition = 0;
  let done = false;
  let lastNote = Date.now();
  while (Date.now() < deadline) {
    if (isCancelled()) throw new Error('Pairing ended before the keys arrived');
    const { response, data } = await requestJson(`${apiBase(serverUrl)}/api/v1/jobs/${jobId}`, { headers }, proxyUrl,
      { ...request, label: 'job status' });
    if (!response.ok) throw new Error(data.error || 'Could not read the derivation job');
    const jobLogs = data.logs || [];
    for (const entry of jobLogs.slice(logCount)) {
      if (entry.msg) onLog(`[worker] ${entry.msg}`);
    }
    logCount = jobLogs.length;
    if (data.status === 'queued' && data.queue_position > 0 && data.queue_position !== queuePosition) {
      queuePosition = data.queue_position;
      lastNote = Date.now();
      onLog(`[oracle] Queue position ${queuePosition} of ${data.queue_total}`);
    }
    if (data.status === 'done') { done = true; break; }
    if (data.status === 'failed') throw new Error(data.error || 'The volunteer worker failed');
    // A job that waits without news still shows the app is alive.
    if (Date.now() - lastNote >= 30000) {
      lastNote = Date.now();
      onLog(`[oracle] still waiting for GarlicSaves (${data.status || 'unknown'})`);
    }
    await sleep(1000);
  }
  if (!done) throw new Error(`GarlicSaves did not finish the PPR job ${jobId} in time`);
  const { response, data } = await requestJson(`${apiBase(serverUrl)}/api/v1/jobs/${jobId}/result`, { headers }, proxyUrl,
    { ...request, deadline: Math.max(deadline, Date.now() + 30000), label: 'job result' });
  if (!response.ok) throw new Error(data.error || 'Could not download the derivation result');
  for (const name of ['key1', 'key2', 'nonce1', 'nonce2']) {
    if (typeof data[name] !== 'string') throw new Error(`Worker result is missing ${name}`);
    const expected = name.startsWith('key') ? 32 : 8;
    if (data[name].length !== expected || !/^[0-9a-f]+$/i.test(data[name])) {
      throw new Error(`Worker returned an invalid ${name}`);
    }
  }
  return Buffer.concat([
    Buffer.from(data.key1, 'hex'),
    Buffer.from(data.key2, 'hex'),
    Buffer.from(data.nonce1, 'hex'),
    Buffer.from(data.nonce2, 'hex'),
  ]);
}

// waitMs: how long a job may wait in the GarlicSaves queue (the pairing
// window for a pairing, 10 minutes otherwise).
// timing: request timeouts and pauses, shorter in tests.
async function startRemoteOracle({ serverUrl, workerKey, proxyUrl, onLog, onFailure = () => {}, waitMs = 600000, timing = {} }) {
  const sockets = new Set();
  const server = net.createServer({ allowHalfOpen: true }, (socket) => {
    sockets.add(socket);
    let input = Buffer.alloc(0);
    let running = false;
    // The backend gave up (its pairing window ended) or the relay stopped:
    // stop asking GarlicSaves about this job. A half-close is not the end:
    // the backend may shut its sending side while it waits for the keys.
    let closed = false;
    socket.on('data', (chunk) => {
      if (running) return;
      input = Buffer.concat([input, chunk]);
      if (input.length < 32) return;
      running = true;
      const clientValue = input.subarray(0, 16).toString('hex');
      const serverValue = input.subarray(16, 32).toString('hex');
      const retry = { ...timing, deadline: Date.now() + waitMs, onLog, isCancelled: () => closed, requestId: randomUUID() };
      (async () => {
        onLog('[oracle] asking GarlicSaves for the PPR keys');
        const { jobId, jobToken } = await submitDerivation(serverUrl, workerKey, clientValue, serverValue, proxyUrl, retry);
        onLog(`[oracle] submitted PPR job ${jobId}`);
        const result = await derivationResult(serverUrl, workerKey, jobId, jobToken, onLog, proxyUrl, waitMs, retry);
        if (!closed) socket.end(result);
      })().catch((error) => {
        if (!closed) {
          onLog(`[oracle] ${error.message}`);
          // GarlicSaves' own words, so a wrong reading of them shows in the log.
          if (error.detail && error.detail !== error.message) onLog(`[oracle] GarlicSaves said: ${String(error.detail).slice(0, 300)}`);
          onFailure(error);
        }
        socket.destroy();
      });
    });
    socket.on('close', () => { closed = true; sockets.delete(socket); });
    socket.on('error', () => { closed = true; sockets.delete(socket); });
  });
  await new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(0, '127.0.0.1', resolve);
  });
  return { server, sockets, port: server.address().port };
}

function stopRemoteOracle(relay) {
  if (!relay) return;
  for (const socket of relay.sockets) socket.destroy();
  relay.server.close();
}

module.exports = { startRemoteOracle, stopRemoteOracle };
