// "The PS5 is not found?" (Help): the card of the network check.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { JSDOM } = require('jsdom');

test('the Help card shows the results, offers Repair on Windows and copies a masked text', async () => {
  const html = fs.readFileSync(path.join(__dirname, '../dist/ui/index.html'), 'utf8');
  const card = html.match(/<div id="networkCheckCard"[\s\S]*?<\/details>\s*<\/div>/)[0];
  const dom = new JSDOM(`<select id="consoleSelect"><option value="192.168.1.40" selected>PS5</option></select>${card}`);
  global.window = dom.window; global.document = dom.window.document;
  dom.window.GarlicPrivateText = require('../dist/ui/private_text.js');
  try {
    delete require.cache[require.resolve('../dist/ui/help.js')];
    const ui = require('../dist/ui/help.js');
    const asked = [];
    let copied = '';
    const api = {
      networkCheck: async ps5 => { asked.push(ps5); return { platform: 'win32', results: [
        { id: 'cards', state: 'ok', title: 'Network card: Wi-Fi (192.168.1.20)' },
        { id: 'blocked', state: 'fail', title: 'Windows blocks the app (block rules: 1)', detail: 'Cancel', fix: 'repair' }] }; },
      networkRepair: async () => true,
    };
    assert.equal(ui.wireNetworkCheck(api, dom.window.document, { writeText: async text => { copied = text; } }), true);
    dom.window.document.getElementById('networkCheckBtn').click();
    await new Promise(resolve => setTimeout(resolve, 10));
    assert.deepEqual(asked, ['192.168.1.40'], 'the chosen PS5 fills the address');
    const rows = [...dom.window.document.querySelectorAll('#networkCheckResults li')];
    assert.deepEqual(rows.map(row => row.className), ['network-check-item is-ok', 'network-check-item is-fail']);
    assert.equal(dom.window.document.getElementById('networkRepairBtn').hidden, false);
    dom.window.document.getElementById('networkCopyBtn').click();
    await new Promise(resolve => setTimeout(resolve, 10));
    assert.match(copied, /\[fail\] Windows blocks the app/);
    assert.doesNotMatch(copied, /192\.168\.1\.20/, 'the address is masked when copied');
  } finally {
    delete global.window; delete global.document;
  }
});
