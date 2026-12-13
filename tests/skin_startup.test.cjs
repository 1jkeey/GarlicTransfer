const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { JSDOM, requestInterceptor, VirtualConsole } = require('jsdom');

const root = path.join(__dirname, '..');
const tick = () => new Promise(resolve => setImmediate(resolve));

// Function = Startup Fixture
async function fixture(t, overrides = {}, setupWindow = () => {}) {
  const calls = [], errors = [];
  let finishStylesheet;
  const virtualConsole = new VirtualConsole();
  virtualConsole.on('jsdomError', error => errors.push(error.message));
  const dom = new JSDOM(fs.readFileSync(path.join(root, 'electron/index.html'), 'utf8'), {
    url: `file://${path.join(root, 'electron/index.html')}`, runScripts: 'dangerously', resources: { interceptors: [requestInterceptor(request => {
      // Keep the theme request pending until the test explicitly signals stylesheet readiness.
      if (request.url.startsWith('garlic-skin:')) return new Promise(resolve => { finishStylesheet = () => resolve(new Response('/* test theme */', { headers: { 'Content-Type': 'text/css' } })); });
    })] }, virtualConsole,
    beforeParse(window) {
      window.eval(fs.readFileSync(path.join(__dirname, 'fixtures/cmp_bridge.js'), 'utf8'));
      const bridge = window.saveTransfer;
      Object.assign(bridge, {
        getSettings: async () => ({ uiLayout: 'saved', output: '/profiles', assets: '/profiles' }),
        getSkins: async () => ({ skins: [{ id: 'saved', name: 'Saved skin', mode: 'dark', colors: { primary: '#123456' } }], warnings: [] }),
        getSkinMascot: () => new Promise(() => {}),
        appearanceReady: () => calls.push({ type: 'ready', skin: window.document.body.dataset.skin,
          theme: window.document.body.dataset.themeLayout, primary: window.document.body.style.getPropertyValue('--primary') }),
        checkForUpdates: async () => { calls.push({ type: 'update' }); return { updateAvailable: false }; },
        ...overrides,
      });
      window.saveAccounts = {
        getState: async () => ({ accounts: [], selectedId: '', useCurrent: true, displayMode: 'name' }),
        onBeforeClose() {},
      };
      setupWindow(window);
    },
  });
  t.after(() => { finishStylesheet?.(); dom.window.close(); });
  await new Promise(resolve => dom.window.addEventListener('load', resolve, { once: true }));
  return { dom, window: dom.window, document: dom.window.document, calls, errors, stylesheetPending: () => Boolean(finishStylesheet), finishStylesheet: () => finishStylesheet() };
}

// Function = Startup Waiting
async function until(condition) {
  const deadline = Date.now() + 4000;
  while (!condition()) {
    if (Date.now() >= deadline) assert.fail('Startup did not settle');
    await new Promise(resolve => setTimeout(resolve, 5));
  }
}

test('the saved skin is applied before startup readiness and update checks, without waiting for its mascot', async t => {
  let finishSettings, finishSkins;
  const f = await fixture(t, {
    getSettings: () => new Promise(resolve => { finishSettings = resolve; }),
    getSkins: () => new Promise(resolve => { finishSkins = resolve; }),
  });
  assert.deepEqual(f.calls, []);
  finishSettings({ uiLayout: 'saved', output: '/profiles', assets: '/profiles' });
  await until(() => finishSkins);
  assert.deepEqual(f.calls, []);
  finishSkins({ skins: [{ id: 'saved', name: 'Saved skin', mode: 'dark', colors: { primary: '#123456' } }], warnings: [] });
  await until(() => f.calls.length === 2);
  assert.deepEqual(f.calls.map(call => call.type), ['ready', 'update']);
  assert.equal(f.calls[0].skin, 'saved');
  assert.equal(f.calls[0].primary, '#123456');
  assert.deepEqual(f.errors, []);
});

test('a saved MOD waits for its stylesheet before startup readiness', async t => {
  let finishSettings;
  const f = await fixture(t, {
    getSettings: () => new Promise(resolve => { finishSettings = resolve; }),
    getSkins: async () => ({ skins: [{ id: 'ext-test', name: 'Test MOD', version: 2, mode: 'dark', colors: {}, baseLayout: 'classic' }], warnings: [] }),
    getSkinTheme: async () => ({ stylesheet: 'garlic-skin://ext-test/theme.css', baseLayout: 'classic', warnings: [] }),
  });
  // Let the initial document load finish before starting the dynamic theme request.
  finishSettings({ uiLayout: 'ext-test', output: '/profiles', assets: '/profiles' });
  await until(() => f.document.getElementById('skinThemeStylesheet') && f.stylesheetPending());
  await tick();
  assert.deepEqual(f.calls, []);
  f.finishStylesheet();
  await until(() => f.calls.length === 2);
  assert.equal(f.calls[0].theme, 'ext-test');
  assert.deepEqual(f.calls.map(call => call.type), ['ready', 'update']);
  assert.deepEqual(f.errors, []);
});

test('startup readiness waits for two actual paint callbacks after applying the saved skin', async t => {
  const frames = [];
  const f = await fixture(t, {}, window => {
    window.requestAnimationFrame = callback => { frames.push(callback); return frames.length; };
  });
  await until(() => frames.length === 1);
  assert.deepEqual(f.calls, []);
  frames.shift()(0);
  await tick();
  assert.equal(frames.length, 1);
  assert.deepEqual(f.calls, []);
  frames.shift()(16);
  await until(() => f.calls.length === 2);
  assert.equal(f.calls[0].skin, 'saved');
  assert.deepEqual(f.calls.map(call => call.type), ['ready', 'update']);
});

test('settings failures still notify readiness and report a usable startup fallback', async t => {
  const f = await fixture(t, { getSettings: async () => { throw new Error('settings unavailable'); } });
  await until(() => f.calls.length === 2);
  assert.match(f.document.getElementById('status').textContent, /Could not load settings: settings unavailable/);
  assert.deepEqual(f.calls.map(call => call.type), ['ready', 'update']);
  assert.deepEqual(f.errors, []);
});

test('a missing skin opens the Classic fallback before signaling readiness', async t => {
  const f = await fixture(t, { getSkins: async () => ({ skins: [], warnings: [] }) });
  await until(() => f.calls.length === 2);
  assert.equal(f.calls[0].skin, 'classic');
  assert.match(f.document.getElementById('layoutStatus').textContent, /Selected skin unavailable/);
  assert.deepEqual(f.errors, []);
});
