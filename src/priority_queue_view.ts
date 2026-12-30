// The GarlicSaves Priority Queue card in Settings: whether this account has
// priority, its plan, how many days are left, when it ends or renews, and the
// buttons that open the GarlicSaves pages in a window of the app (get or renew
// priority, manage or cancel it on the account page). Same information as the
// supporter card of the GarlicTransfer-iOS port (SupporterMembershipCard.swift).
(function (root, build) {
  const api = build();
  if (typeof module === 'object' && module.exports) module.exports = api;
  if (root) root.GarlicPriorityView = api;
})(typeof window !== 'undefined' ? window : null, function () {
  const plain = (source, ...values) => (typeof source === 'string' ? source
    : source.reduce((text, part, index) => text + part + (index < values.length ? values[index] : ''), ''));

  // Function = Element
  function el(document, tag, className, text?) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = text;
    return node;
  }

  // Function = Date Text
  // withTime: a 24-hour pass ends at an hour, in local time.
  function dateText(value, language, withTime = false) {
    const date = new Date(value);
    if (!Number.isFinite(date.getTime())) return '';
    const format: Intl.DateTimeFormatOptions = withTime ? { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }
      : { year: 'numeric', month: 'short', day: 'numeric', timeZone: 'UTC' };
    try { return new Intl.DateTimeFormat(language || undefined, format).format(date); }
    catch { return date.toISOString().slice(0, withTime ? 16 : 10).replace('T', ' '); }
  }

  // Function = Row
  function row(document, label, value, className?) {
    const item = el(document, 'div', `priority-row${className ? ` ${className}` : ''}`);
    item.append(el(document, 'span', 'priority-row-label', label), el(document, 'strong', 'priority-row-value', value));
    return item;
  }

  // Function = Cloud Chip
  // Whether a plan has the 25 GB of cloud backups: the one difference between
  // two plans at the same price.
  function cloudChip(document, t, included) {
    return el(document, 'span', `priority-chip${included ? ' on' : ''}`, `${included ? '✓' : '✕'} ${t('Cloud backups')}${included ? ' · 25 GB' : ''}`);
  }

  // Function = Benefits
  // As the GarlicSaves priority page says (28 December 2026).
  function benefits(document, t, muted, info?) {
    const list = el(document, 'ul', `priority-benefits${muted ? ' muted' : ''}`);
    const items = [t('Your jobs go through the priority queue, even when the free queue is full or closed'),
      info?.allowance ? t`Up to ${info.allowance.limit} successful API jobs; PPR requests and failed jobs do not count`
        : t('Unlimited successful API jobs'),
      t('Up to 15 jobs a minute, PPR included, and 2 save jobs at the same time')];
    if (info?.cloud === true) items.push(t('25 GB to keep your saves online, in the Library'));
    for (const text of items) list.append(el(document, 'li', '', text));
    return list;
  }

  // Function = Offer
  // The plans of the GarlicSaves page since 28/12/2026: the three main ones,
  // then the shorter passes it still sells.
  function offer(document, t) {
    const wrapper = el(document, 'div', 'priority-offer');
    const plans = el(document, 'div', 'priority-plans');
    const plan = (name, price, period, detail, tag = '', best = false) => {
      const box = el(document, 'div', `priority-plan${best ? ' featured' : ''}`);
      const head = el(document, 'div', 'priority-plan-head');
      head.append(el(document, 'span', 'priority-plan-name', name));
      if (tag) head.append(el(document, 'span', 'priority-plan-tag', tag));
      const cost = el(document, 'div', 'priority-plan-cost');
      cost.append(el(document, 'strong', 'priority-plan-price', price), el(document, 'span', 'priority-plan-period', period));
      box.append(head, cost, cloudChip(document, t, true), el(document, 'small', 'priority-plan-detail', detail));
      return box;
    };
    plans.append(
      plan(t('Monthly plan'), '$5', t('per month'), t('Renews every month until you cancel it.')),
      plan(t('Four months'), '$15', t('for 120 days'), t('Paid once, no renewal. Supporter role on Discord and closer support.'), '−25 %'),
      plan(t('One year'), '$39.99', t('for 365 days'), t('Paid once, no renewal. Supporter role on Discord and closer support.'), '−33 %', true),
    );
    const other = el(document, 'div', 'priority-passes');
    const pass = (name, price, detail, cloud) => {
      const line = el(document, 'div', 'priority-pass');
      line.append(el(document, 'strong', 'priority-pass-price', price), el(document, 'span', 'priority-pass-name', name),
        el(document, 'span', 'priority-pass-detail', detail), cloudChip(document, t, cloud));
      return line;
    };
    other.append(el(document, 'p', 'priority-passes-title', t('Passes paid once')),
      pass(t('30-day pass'), '$5', t('Unlimited successful API jobs'), false),
      pass(t('Supporter for 65 days'), '$10', t('Unlimited successful API jobs'), true));
    wrapper.append(plans, other);
    return wrapper;
  }

  // Function = Meter
  // The big figure of an active plan: jobs left (24-hour pass, single-use
  // pack), else hours (24-hour pass) or days left, with a bar.
  function meter(document, t, info) {
    const box = el(document, 'div', 'priority-meter');
    const allowance = info.allowance;
    let value, label, fraction, level = 'ok';
    if (allowance) {
      value = allowance.remaining;
      label = allowance.remaining === 1 ? t('API job left') : t('API jobs left');
      fraction = allowance.remaining / allowance.limit;
      if (allowance.remaining === 0) level = 'out';
      else if (allowance.remaining <= Math.max(3, Math.ceil(allowance.limit / 10))) level = 'low';
    } else if (info.state !== 'active') {
      value = '0';
      label = t('Access has ended');
      fraction = 0;
      level = 'out';
    } else if (info.plan === 'dayPass' && Number.isSafeInteger(info.hoursLeft)) {
      value = info.hoursLeft;
      label = info.hoursLeft === 1 ? t('hour left') : t('hours left');
      fraction = info.timeFraction;
    } else if (info.daysLeft !== null && info.daysLeft !== undefined) {
      value = info.daysLeft;
      label = info.daysLeft === 1 ? t('day left') : t('days left');
      fraction = info.timeFraction;
      if (info.daysLeft <= 3) level = 'low';
    } else return null;
    box.dataset.level = level;
    box.append(el(document, 'strong', 'priority-meter-value', String(value)), el(document, 'span', 'priority-meter-label', label));
    if (typeof fraction === 'number') {
      const bar = el(document, 'div', 'priority-bar');
      bar.setAttribute('role', 'progressbar');
      bar.setAttribute('aria-valuemin', '0');
      bar.setAttribute('aria-valuemax', '100');
      bar.setAttribute('aria-valuenow', String(Math.round(fraction * 100)));
      const fill = el(document, 'span', 'priority-bar-fill');
      fill.style.width = `${Math.round(fraction * 100)}%`;
      bar.append(fill);
      box.append(bar);
    }
    if (allowance) box.append(el(document, 'small', 'priority-meter-sub', t`${allowance.used} of ${allowance.limit} used`));
    return box;
  }

  // Function = Plan Name
  function planName(t, plan) {
    return plan === 'monthly' ? t('Monthly plan') : plan === 'oneTime' ? t('30-day pass')
      : plan === 'dayPass' ? t('24-hour pass') : plan === 'supporter' ? 'Supporter'
        : plan === 'fourMonths' ? t('Four months') : plan === 'annual' ? t('One year')
        : plan === 'singleUse' ? t('Single-use pack') : t('Priority plan');
  }

  // Function = Renewal Note
  function renewalNote(t, info) {
    if (info.usedUp) return t('Every job of this plan is used. Get another one on GarlicSaves to have priority again.');
    if (info.state === 'expired') return t('Priority has ended. Renew it on GarlicSaves to get priority again.');
    if (info.plan === 'dayPass') return t('A 24-hour pass does not renew. Get another one when it ends or its jobs run out.');
    if (info.plan === 'supporter') return t('The Supporter plan does not renew. Renew it before the end date to keep priority.');
    if (['oneTime', 'fourMonths', 'annual'].includes(info.plan)) return t('This plan does not renew. Renew it before the end date to keep priority.');
    if (info.plan === 'singleUse') return t('A single-use pack ends when its jobs run out. Get another plan on GarlicSaves then.');
    if (info.autoRenew === true) return t('Your plan renews automatically. Manage or cancel opens your GarlicSaves account, where you can cancel it; priority stays until the end date.');
    if (info.autoRenew === false) return t('Automatic renewal is off. Priority stays until the end date.');
    return t('GarlicSaves did not say whether the plan renews. Check it in your GarlicSaves account.');
  }

  // Function = Error Text
  // Messages of priority_queue.cjs, translated.
  function errorText(t, error) {
    const text = String(error || '');
    const http = text.match(/^GarlicSaves account status is not available \(HTTP (\d{3})\)\.$/);
    if (http) return t`GarlicSaves account status is not available (HTTP ${http[1]}).`;
    if (text === 'GarlicSaves sent account details this app does not understand.') return t('GarlicSaves sent account details this app does not understand.');
    if (text === 'GarlicSaves did not answer in time.') return t('GarlicSaves did not answer in time.');
    return text || t('GarlicSaves did not answer. Try again in a moment.');
  }

  // Function = Render
  // status: { state: 'loading' | 'unauthorized' | 'rejected' | 'unavailable' | 'ok', ... }
  function render(card, status, options: any = {}) {
    const document = card.ownerDocument;
    const t = options.t || plain;
    const language = options.language || document.documentElement.lang || undefined;
    const body = card.querySelector('#priorityBody');
    const get = card.querySelector('#priorityGetBtn');
    const manage = card.querySelector('#priorityManageBtn');
    const info = status?.state === 'ok' ? status.membership || { state: 'none' } : null;
    const state = info ? info.state : status?.state || 'loading';
    card.dataset.priority = state;
    const badge = (text, kind) => el(document, 'p', `priority-badge priority-badge-${kind}`, text);
    const parts = [];
    if (state === 'loading') parts.push(badge(t('Checking your GarlicSaves account…'), 'muted'));
    else if (state === 'unauthorized') {
      parts.push(badge(t('Not signed in'), 'muted'),
        el(document, 'p', 'card-hint', t('Authorize this installation in Oracle to see your priority status here. You can still get priority on GarlicSaves.')),
        offer(document, t), benefits(document, t, true));
    } else if (state === 'rejected') {
      parts.push(badge(t('Key refused'), 'warn'),
        el(document, 'p', 'card-hint', t('GarlicSaves refused this installation\'s key. Authorize this installation again in Oracle.')));
    } else if (state === 'unavailable') {
      parts.push(badge(t('Status unavailable'), 'warn'), el(document, 'p', 'card-hint', errorText(t, status.error)));
    } else if (state === 'none') {
      parts.push(badge(t('Not taken'), 'muted'),
        el(document, 'p', 'card-hint', t('Free saves use the shared queue. Free transfers currently allow 15 PPR requests per rolling 12 hours. Check your balance in Account on GarlicSaves.')),
        offer(document, t), benefits(document, t, true));
    } else {
      const active = state === 'active';
      parts.push(badge(info.usedUp ? t('Jobs used up') : active ? t('Priority active') : t('Priority expired'), active ? 'ok' : 'warn'));
      const summary = el(document, 'div', 'priority-summary');
      const big = meter(document, t, info);
      if (big) summary.append(big);
      const rows = el(document, 'div', 'priority-rows');
      rows.append(row(document, t('Plan'), planName(t, info.plan)));
      if (status.username) {
        const account = row(document, t('Account'), status.username);
        account.querySelector('.priority-row-value').dataset.youtubePrivate = '';
        rows.append(account);
      }
      if (info.expiresAt) rows.append(row(document, active ? t('Ends on') : t('Ended on'), dateText(info.expiresAt, language, info.plan === 'dayPass')));
      if (!['oneTime', 'singleUse', 'dayPass', 'supporter', 'fourMonths', 'annual'].includes(info.plan) && (info.plan === 'monthly' || info.autoRenew !== null)) {
        const value = info.autoRenew === true ? t('On') : info.autoRenew === false ? t('Off') : t('Not verified');
        rows.append(row(document, t('Automatic renewal'), value, info.autoRenew === true ? 'on' : ''));
      }
      // What GarlicSaves answers for this account; the plan does not tell.
      if (active) rows.append(row(document, t('Cloud backups'), info.cloud === true ? '25 GB' : info.cloud === false ? t('Off') : t('Not verified'), info.cloud === true ? 'on' : ''));
      if (active && info.nextRenewal) rows.append(row(document, t('Next renewal'), dateText(info.nextRenewal, language)));
      summary.append(rows);
      const note = el(document, 'p', 'priority-note');
      note.append(el(document, 'span', 'priority-note-icon', 'i'), el(document, 'span', '', renewalNote(t, info)));
      if (big?.dataset.level === 'low' && info.allowance) note.dataset.level = 'low';
      parts.push(summary, note, benefits(document, t, !active, info));
      // Ended, or without the cloud: the plans, to compare.
      if (!active || info.cloud === false) {
        const more = el(document, 'details', 'priority-more');
        more.append(el(document, 'summary', '', t('See the plans')), offer(document, t));
        more.open = !active;
        parts.push(more);
      }
    }
    if (status?.checked) parts.push(el(document, 'p', 'priority-checked', t`Checked at ${dateText(status.checked, language)} ${new Date(status.checked).toLocaleTimeString(language || undefined, { hour: '2-digit', minute: '2-digit' })}`));
    body.replaceChildren(...parts);
    if (get) {
      const renew = state === 'expired' || (state === 'active' && (['oneTime', 'dayPass', 'supporter', 'singleUse', 'fourMonths', 'annual'].includes(info.plan) || info.autoRenew === false));
      get.textContent = renew ? t('Renew priority') : t('Get priority');
      get.hidden = state === 'active' && !renew;
    }
    if (manage) manage.hidden = !['active', 'expired', 'rejected', 'unavailable'].includes(state);
    return state;
  }

  // Function = Wire
  // api: { priorityStatus(), priorityOpen(kind) }. The open promise ends when
  // the GarlicSaves window closes; the card then reads the status again.
  function wire(card, api, options: any = {}) {
    if (!card || !api || card.dataset.wired) return null;
    card.dataset.wired = '1';
    const t = options.t || plain;
    const note = card.querySelector('#priorityStatus');
    const buttons = ['#priorityGetBtn', '#priorityManageBtn', '#priorityRefreshBtn'].map(selector => card.querySelector(selector));
    let reading = null;
    async function refresh() {
      if (reading) return reading;
      buttons[2] && (buttons[2].disabled = true);
      reading = (async () => {
        try {
          let status;
          try { status = await api.priorityStatus(); } catch (error) { status = { state: 'unavailable', error: error.message }; }
          // The GarlicSaves statistics panel follows it (free queue or yours).
          try { options.onStatus?.(status); } catch {}
          return render(card, status, options);
        } finally { reading = null; if (buttons[2]) buttons[2].disabled = false; }
      })();
      return reading;
    }
    async function open(kind) {
      if (note) note.textContent = t('GarlicSaves is open in a window. Close it when you are done to update the status here.');
      try {
        await api.priorityOpen(kind);
        if (note) note.textContent = '';
      } catch (error) {
        if (note) note.textContent = t`Could not open GarlicSaves: ${error.message}`;
      }
      await refresh();
    }
    buttons[0]?.addEventListener('click', () => open('get'));
    buttons[1]?.addEventListener('click', () => open('manage'));
    buttons[2]?.addEventListener('click', () => refresh());
    render(card, { state: 'loading' }, options);
    return { refresh, open };
  }

  return { render, wire, dateText };
});
