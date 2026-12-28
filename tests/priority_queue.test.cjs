// GarlicSaves Priority Queue: the card of Settings.
const test = require('node:test');
const assert = require('node:assert/strict');
const { JSDOM } = require('jsdom');
const view = require('../dist/ui/priority_queue_view.js');

function card() {
  const dom = new JSDOM(`<div id="priorityCard"><div id="priorityBody"></div>
    <button id="priorityGetBtn"></button><button id="priorityManageBtn" hidden></button><button id="priorityRefreshBtn"></button>
    <p id="priorityStatus"></p></div>`);
  return dom.window.document.getElementById('priorityCard');
}

test('the card shows every state with the right buttons', () => {
  const el = card();
  const text = () => el.querySelector('#priorityBody').textContent;
  const get = el.querySelector('#priorityGetBtn'), manage = el.querySelector('#priorityManageBtn');
  view.render(el, { state: 'unauthorized' }, { language: 'en-US' });
  assert.match(text(), /Not signed in.*Authorize this installation.*Good.*24-hour pass.*\$3.*Better.*Most popular.*\$5.*Best.*Supporter for 65 days.*\$10/);
  assert.equal(el.querySelectorAll('.priority-plan').length, 3);
  assert.equal(el.querySelectorAll('.priority-plan.featured').length, 1, 'only the 30-day plan is highlighted');
  assert.deepEqual([get.textContent, get.hidden, manage.hidden], ['Get priority', false, true]);
  view.render(el, { state: 'ok', username: 'tester', membership: { state: 'none' } });
  assert.match(text(), /Not taken.*free queue/);
  const active = { state: 'active', plan: 'monthly', expiresAt: '2026-12-20T00:00:00.000Z', daysLeft: 12, autoRenew: true, nextRenewal: '2026-12-20T00:00:00.000Z' };
  view.render(el, { state: 'ok', username: 'tester', membership: active, checked: '2026-12-08T12:00:00.000Z' }, { language: 'en-US' });
  assert.match(text(), /Priority active/);
  assert.match(text(), /12days left/);
  assert.equal(el.querySelector('.priority-meter').dataset.level, 'ok');
  assert.match(text(), /PlanMonthly plan/);
  assert.match(text(), /Ends onDec 20, 2026/);
  assert.match(text(), /Automatic renewalOn/);
  assert.match(text(), /Next renewalDec 20, 2026/);
  assert.match(text(), /cancel it/);
  assert.ok(el.querySelector('[data-youtube-private]').textContent === 'tester', 'the account name blurs in Privacy mode');
  assert.deepEqual([get.hidden, manage.hidden, el.dataset.priority], [true, false, 'active']);
  view.render(el, { state: 'ok', membership: { ...active, plan: 'oneTime', autoRenew: false, nextRenewal: null, daysLeft: 1 } });
  assert.match(text(), /1day left/);
  assert.equal(el.querySelector('.priority-meter').dataset.level, 'low', 'a plan that ends soon shows in gold');
  assert.doesNotMatch(text(), /Automatic renewal/);
  assert.deepEqual([get.textContent, get.hidden], ['Renew priority', false]);
  view.render(el, { state: 'ok', membership: { ...active, state: 'expired', daysLeft: 0, autoRenew: false, nextRenewal: null } });
  assert.match(text(), /Priority expired.*Access has ended.*Ended on/);
  assert.doesNotMatch(text(), /Next renewal/);
  assert.equal(get.textContent, 'Renew priority');
  view.render(el, { state: 'rejected' });
  assert.match(text(), /Key refused/);
  assert.equal(manage.hidden, false);
  view.render(el, { state: 'unavailable', error: 'GarlicSaves account status is not available (HTTP 502).' });
  assert.match(text(), /Status unavailable.*HTTP 502/);
});

test('the card translates its texts', () => {
  const el = card();
  const t = (source, ...values) => `«${typeof source === 'string' ? source : source.join('{}')}»${values.join('')}`;
  view.render(el, { state: 'ok', membership: { state: 'none' } }, { t });
  assert.match(el.textContent, /«Not taken»/);
  assert.match(el.querySelector('#priorityGetBtn').textContent, /«Get priority»/);
});

test('opening GarlicSaves reads the status again when the window closes', async () => {
  const el = card();
  const calls = [];
  let finish;
  const api = {
    priorityStatus: async () => { calls.push('status'); return { state: 'ok', membership: { state: 'none' } }; },
    priorityOpen: kind => { calls.push(kind); return new Promise(resolve => { finish = resolve; }); },
  };
  const control = view.wire(el, api);
  assert.equal(view.wire(el, api), null, 'wired once');
  assert.match(el.textContent, /Checking your GarlicSaves account/);
  await control.refresh();
  assert.match(el.textContent, /Not taken/);
  el.querySelector('#priorityGetBtn').click();
  await new Promise(resolve => setImmediate(resolve));
  assert.match(el.querySelector('#priorityStatus').textContent, /open in a window/);
  finish({ closed: true });
  await new Promise(resolve => setTimeout(resolve, 10));
  assert.deepEqual(calls, ['status', 'get', 'status']);
  assert.equal(el.querySelector('#priorityStatus').textContent, '');
  api.priorityOpen = async () => { throw new Error('no window'); };
  await control.open('manage');
  assert.match(el.querySelector('#priorityStatus').textContent, /Could not open GarlicSaves: no window/);
});

test('the card counts the jobs of a 24-hour pass and says when they run out', () => {
  const el = card();
  const text = () => el.querySelector('#priorityBody').textContent;
  const get = el.querySelector('#priorityGetBtn');
  const pass = { state: 'active', plan: 'dayPass', expiresAt: '2026-12-17T03:00:00.000Z', daysLeft: 1, hoursLeft: 15, timeFraction: 0.63, autoRenew: false, nextRenewal: null,
    allowance: { limit: 100, used: 37, remaining: 63 }, usedUp: false };
  view.render(el, { state: 'ok', membership: pass }, { language: 'en-US' });
  assert.match(text(), /63API jobs left.*37 of 100 used/);
  assert.match(text(), /Plan24-hour pass/);
  assert.match(text(), /Up to 100 successful API jobs, PPR included/);
  assert.doesNotMatch(text(), /Automatic renewal/);
  assert.equal(el.querySelector('.priority-bar').getAttribute('aria-valuenow'), '63');
  assert.deepEqual([get.textContent, get.hidden], ['Renew priority', false]);
  view.render(el, { state: 'ok', membership: { ...pass, allowance: { limit: 100, used: 98, remaining: 2 } } });
  assert.equal(el.querySelector('.priority-meter').dataset.level, 'low');
  view.render(el, { state: 'ok', membership: { ...pass, allowance: null } });
  assert.match(text(), /15hours left/);
  view.render(el, { state: 'ok', membership: { ...pass, state: 'expired', usedUp: true, allowance: { limit: 100, used: 100, remaining: 0 } } });
  assert.match(text(), /Jobs used up.*0API jobs left.*Every job of this plan is used/);
  assert.equal(el.querySelector('.priority-meter').dataset.level, 'out');
  const supporter = { state: 'active', plan: 'supporter', expiresAt: '2027-02-09T12:00:00.000Z', daysLeft: 55, timeFraction: 0.85, autoRenew: false, nextRenewal: null };
  view.render(el, { state: 'ok', membership: supporter }, { language: 'en-US' });
  assert.match(text(), /55days left.*PlanSupporter for 65 days.*does not renew/);
});
