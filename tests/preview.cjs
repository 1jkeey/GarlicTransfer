// Browser-only renderer preview. The test fixture answers in place of the app.
const fs = require('node:fs');
const http = require('node:http');
const path = require('node:path');
const root = path.join(__dirname, '..', 'dist', 'ui');
const skinsRoot = path.join(__dirname, '..', 'data/skins');
const read = file => fs.readFileSync(path.join(root, file), 'utf8');
const port = Number(process.argv[2] ?? 4173);
if (!Number.isInteger(port) || port < 1 || port > 65535) {
  console.error('Expected a port between 1 and 65535. Try npm run preview -- 4174');
  process.exit(1);
}

// Serve only the renderer's scripts, styles and bundled skin artwork.
const assets = new Map();
function renderPage() {
  const source = read('index.html');
  for (const [, file] of source.matchAll(/(?:src|href)="([\w/-]+\.(?:js|cjs|css))"/g)) {
    assets.set('/' + file, path.join(root, file));
  }
  return source.replace('<script src="i18n.js">', '<script src="/preview.js"></script><script src="i18n.js">');
}

const skins = [];
for (const dir of fs.readdirSync(skinsRoot, { withFileTypes: true })) {
  if (!dir.isDirectory()) continue;
  const id = dir.name;
  const mascot = `skins/${id}/mascot.png`;
  assets.set('/' + mascot, path.join(skinsRoot, id, 'mascot.png'));
  skins.push({ ...JSON.parse(fs.readFileSync(path.join(skinsRoot, id, 'skin.json'), 'utf8')), id });
}
const { version } = require('../package.json');
const preview = fs.readFileSync(path.join(__dirname, 'fixtures/cmp_bridge.js'), 'utf8') + `
(() => {
  const params = new URLSearchParams(location.search);
  const lang = params.get('language') || 'zh-CN';
  const api = window.saveTransfer;
  const skins = ${JSON.stringify(skins)};
  const { getSettings, saveSettings } = api;
  let layout = params.get('skin') || 'classic';
  Object.assign(api, {
    version: async () => '${version} · ' + (lang === 'zh-CN' ? '网页预览' : 'Preview'),
    getSettings: async () => ({ ...await getSettings(), uiLayout: layout, uiLanguage: lang }),
    saveSettings: async value => {
      layout = value.uiLayout || layout;
      await saveSettings(value);
      return value.uiLanguage && value.uiLanguage !== lang;
    },
    reloadLanguage: async () => {
      params.set('language', window.GarlicI18n.resolve(window.cmpFixture.settings.uiLanguage, navigator.languages));
      params.set('skin', layout);
      params.set('page', 'settings');
      location.search = params;
      return true;
    },
    getSkins: async () => ({ skins, warnings: [] }),
    getSkinMascot: async id => ({ mascot: '/skins/' + id + '/mascot.png' }),
    checkForUpdates: async () => ({ updateAvailable: false }),
    setYouTubeMode: async enabled => enabled,
    priorityStatus: async () => ({ state: 'unauthorized' }),
  });
  window.saveAccounts = {
    getState: async () => ({ accounts: [], selectedId: '', useCurrent: true, displayMode: 'name' }),
    onBeforeClose() {},
  };
})();`;

const host = '127.0.0.1';
const address = `http://${host}:${port}`;
const server = http.createServer((req, res) => {
  const url = new URL(req.url, address);
  const key = url.pathname;
  res.setHeader('Cache-Control', 'no-store');
  if (key === '/' && !url.searchParams.has('language')) {
    url.searchParams.set('language', 'zh-CN');
    res.writeHead(302, { Location: '/' + url.search });
    return res.end();
  }
  if (key === '/') {
    res.setHeader('Content-Type', 'text/html; charset=utf-8');
    return res.end(renderPage());
  }
  if (key === '/preview.js' || assets.has(key)) {
    res.setHeader('Content-Type', key.endsWith('.css') ? 'text/css' : key.endsWith('.png') ? 'image/png' : 'text/javascript; charset=utf-8');
    if (key === '/preview.js') return res.end(preview);
    return fs.createReadStream(assets.get(key)).on('error', () => {
      if (!res.headersSent) res.writeHead(404);
      res.end();
    }).pipe(res);
  }
  res.writeHead(404);
  res.end();
});
server.on('error', error => {
  console.error(error.code === 'EADDRINUSE' ? `Port ${port} is in use. Try npm run preview -- ${port === 4174 ? 4175 : 4174}` : error.message);
  process.exitCode = 1;
});
server.listen(port, host, () => console.log(`GarlicTransfer preview (mock data)  ${address}/`));
