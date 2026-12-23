// Library filters and sort.
//
// The Library search already finds a game name, a game ID (PPSA/CUSA), a
// file, a user and an Account ID. These filters narrow it down by platform
// (PS5 / PS4) and size, and sort the saves by date, name or size. The choices
// are kept on this PC (localStorage, libraryFilters).
(function (root, factory) {
  const api = factory(root);
  if (typeof module === 'object' && module.exports) module.exports = api;
  else root.GarlicLibraryFilters = api;
})(typeof window !== 'undefined' ? window : globalThis, function (root) {
  'use strict';

  const STORAGE_KEY = 'libraryFilters';
  const MIB = 1024 * 1024;
  const PLATFORMS = ['all', 'ps5', 'ps4'];
  const SIZES = { all: [0, Infinity], small: [0, MIB], medium: [MIB, 100 * MIB], large: [100 * MIB, Infinity] };
  const SORTS = ['default', 'newest', 'oldest', 'name', 'largest'];
  const DEFAULTS = Object.freeze({ platform: 'all', size: 'all', sort: 'default' });

  // Function = Platform
  // PS5 for a PPSA game, PS4 for a CUSA game, from the entry's platform or ID.
  function platform(save) {
    const entry = save?.entry || {};
    const known = String(entry.platform || '').toLowerCase();
    if (known === 'ps5' || known === 'ps4') return known;
    const title = String(entry.title || '').toUpperCase();
    return title.startsWith('PPSA') ? 'ps5' : title.startsWith('CUSA') ? 'ps4' : 'other';
  }

  // Function = Save Size
  // The whole save (all its files), not just the file of this row.
  function saveSize(save) {
    const files = Array.isArray(save?.entry?.files) && save.entry.files.length ? save.entry.files : [save?.file || {}];
    return files.reduce((sum, file) => sum + (Number(file?.size) || 0), 0);
  }

  // Function = Save Date
  function saveDate(save) {
    const value = Number(save?.file?.modifiedAt) || 0;
    return value > 0 ? value : 0;
  }

  // Function = Save Name
  function saveName(save) {
    const entry = save?.entry || {};
    const name = entry.name && entry.name !== 'Unknown title' ? entry.name : entry.title;
    return String(name || save?.file?.file || '');
  }

  function clean(choice: any = {}) {
    return {
      platform: PLATFORMS.includes(choice.platform) ? choice.platform : DEFAULTS.platform,
      size: Object.hasOwn(SIZES, choice.size) ? choice.size : DEFAULTS.size,
      sort: SORTS.includes(choice.sort) ? choice.sort : DEFAULTS.sort,
    };
  }

  // localStorage throws in a page without an origin: no storage then.
  function store() {
    try { return root.localStorage; } catch { return null; }
  }

  function read(storage = store()) {
    try { return clean(JSON.parse(storage?.getItem(STORAGE_KEY) || '{}') || {}); } catch { return { ...DEFAULTS }; }
  }

  function save(choice, storage = store()) {
    const value = clean(choice);
    try { storage?.setItem(STORAGE_KEY, JSON.stringify(value)); } catch { /* private window: not kept */ }
    return value;
  }

  // Function = Active
  // True when a filter hides saves (the sort alone hides nothing).
  function active(choice) {
    const value = clean(choice);
    return value.platform !== 'all' || value.size !== 'all';
  }

  // Function = Apply
  // Filtered and sorted copy; the order of equal saves stays as it was.
  function apply(saves, choice) {
    const value = clean(choice);
    const [min, max] = SIZES[value.size];
    const kept = (saves || []).filter(item => {
      if (value.platform !== 'all' && platform(item) !== value.platform) return false;
      const size = saveSize(item);
      return size >= min && size < max;
    });
    if (value.sort === 'default') return kept;
    const order = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });
    const compare = {
      newest: (a, b) => saveDate(b) - saveDate(a),
      oldest: (a, b) => (saveDate(a) || Infinity) - (saveDate(b) || Infinity),
      name: (a, b) => order.compare(saveName(a), saveName(b)),
      largest: (a, b) => saveSize(b) - saveSize(a),
    }[value.sort];
    return kept.map((item, index) => ({ item, index }))
      .sort((a, b) => compare(a.item, b.item) || a.index - b.index)
      .map(({ item }) => item);
  }

  // Function = Wire
  // The three selects of the Library; `onChange` redraws the list.
  function wire(document, onChange, storage = store()) {
    const ids = { platform: 'libraryPlatformFilter', size: 'librarySizeFilter', sort: 'librarySort' };
    const selects = Object.fromEntries(Object.entries(ids).map(([key, id]) => [key, document.getElementById(id)]));
    if (!selects.platform || selects.platform.dataset.wired) return false;
    const current = read(storage);
    for (const [key, select] of Object.entries(selects)) {
      if (!select) continue;
      select.dataset.wired = '1';
      select.value = current[key];
      select.addEventListener('change', () => {
        save(Object.fromEntries(Object.entries(selects).map(([name, item]) => [name, item?.value])), storage);
        onChange();
      });
    }
    return true;
  }

  return { apply, active, read, save, wire, platform, saveSize, saveDate, DEFAULTS, STORAGE_KEY };
});
