// Upload queue.
//
// "Send one by one" on the Upload page: each save is its own transfer, the
// next one starts when the previous one ends, also after an error (the PS5
// already skips a save it has). Each transfer carries the queue ID, its place
// and the queue size, so History shows them together.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else root.GarlicUploadQueue = api;
})(typeof window !== 'undefined' ? window : globalThis, function () {
  'use strict';

  // Function = Create
  // base: the upload options of the whole selection; one item per save.
  function create({ base, entryIds, saves = [], userId = '', id = `q${Date.now().toString(36)}` }) {
    const items = (entryIds || []).map((entryId, index) => ({
      entryId,
      save: saves.find(save => save?.id === entryId) || saves[index] || null,
      outcome: null,
      message: '',
    }));
    return { id, base, userId, items, index: 0 };
  }

  // Function = Request
  // The upload options for one save of the queue.
  function request(queue, index) {
    const item = queue.items[index];
    const title = item.save?.title || item.save?.titleId;
    queue.index = index;
    return {
      ...queue.base,
      entryIds: [item.entryId],
      historyTitles: title ? [title] : [],
      historyQueue: { id: queue.id, index: index + 1, size: queue.items.length },
    };
  }

  // Function = Record
  function record(queue, outcome, message = '') {
    const item = queue.items[queue.index];
    if (!item || item.outcome) return;
    item.outcome = ['done', 'error', 'stopped'].includes(outcome) ? outcome : 'error';
    item.message = String(message || '');
  }

  // Function = Next
  // The place of the next save to send, or null at the end.
  function next(queue) {
    const index = queue.items.findIndex(item => !item.outcome);
    return index < 0 ? null : index;
  }

  // Function = Summary
  function summary(queue) {
    const count = outcome => queue.items.filter(item => item.outcome === outcome).length;
    return { done: count('done'), failed: count('error') + count('stopped'), left: count(null) };
  }

  // Function = Group History
  // History entries in order, with the transfers of one queue under one item:
  // { queue: { id, size }, entries: [...] } next to plain entries.
  function groupHistory(entries) {
    const result = [];
    const groups = new Map();
    for (const entry of entries || []) {
      const queue = entry?.queue;
      if (!queue || typeof queue.id !== 'string') { result.push(entry); continue; }
      let group = groups.get(queue.id);
      if (!group) {
        group = { queue: { id: queue.id, size: Number(queue.size) || 0 }, entries: [] };
        groups.set(queue.id, group);
        result.push(group);
      }
      group.entries.push(entry);
    }
    return result;
  }

  return { create, request, record, next, summary, groupHistory };
});
