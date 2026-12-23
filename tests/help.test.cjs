const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { JSDOM } = require('jsdom');

// Function = Help Page
function helpPage() {
  const html = fs.readFileSync(path.join(__dirname, '../dist/ui/index.html'), 'utf8');
  const start = html.indexOf('<section id="helpPage"'), end = html.indexOf('</section>', start) + 10;
  const dom = new JSDOM(`${html.slice(start, end)}<div id="log">10:00 Paired with 192.168.1.20\n10:02 Upload failed: refused\n</div>`,
    { url: 'http://localhost/', runScripts: 'outside-only' });
  dom.window.eval(fs.readFileSync(path.join(__dirname, '../dist/ui/private_text.js'), 'utf8'));
  dom.window.eval(fs.readFileSync(path.join(__dirname, '../dist/ui/help.js'), 'utf8'));
  return dom;
}

test('the Help search shows matching questions, hides empty groups and says when nothing matches', () => {
  const dom = helpPage();
  try {
    const { document, Event } = dom.window;
    assert.equal(dom.window.GarlicHelp.wireSearch(document), true);
    const input = document.getElementById('helpSearch');
    const items = [...document.querySelectorAll('details.faq')];
    const before = items.map(item => item.open);
    input.value = 'CUSA'; input.dispatchEvent(new Event('input'));
    const shown = items.filter(item => !item.hidden);
    assert.equal(shown.length, 1);
    assert.match(shown[0].querySelector('summary').textContent, /PS4 save/);
    assert.equal(shown[0].open, true);
    assert.deepEqual([...document.querySelectorAll('.help-group')].filter(group => !group.hidden).map(group => group.textContent), ['Transfers']);
    input.value = 'zzzz'; input.dispatchEvent(new Event('input'));
    assert.equal(document.getElementById('helpNoResult').hidden, false);
    input.value = ''; input.dispatchEvent(new Event('input'));
    assert.deepEqual(items.map(item => item.open), before, 'back as it was');
    assert.ok(items.every(item => !item.hidden));
  } finally {
    dom.window.close();
  }
});

test('Report a problem sends what happened and the failing log lines, hidden, and copies a summary', async () => {
  const dom = helpPage();
  try {
    const { document } = dom.window;
    const sent = [], copied = [], opened = [];
    Object.defineProperty(dom.window.navigator, 'clipboard', { value: { writeText: async text => copied.push(text) } });
    const api = {
      bugReport: async (log, details) => { sent.push([log, details]); return { name: 'r.zip', bytes: 2048 }; },
      bugSummary: async details => `summary ${details.area}`,
      openIssues: async () => opened.push(true),
    };
    assert.equal(dom.window.GarlicHelp.wireReport(api, document), true);
    document.getElementById('reportArea').value = 'pairing';
    document.getElementById('reportText').value = 'Pairing loops at 192.168.1.20';
    document.getElementById('bugReportBtn').click();
    await new Promise(resolve => setTimeout(resolve, 0));
    assert.match(sent[0][0], /Paired with \[hidden\]/);
    assert.deepEqual(JSON.parse(JSON.stringify(sent[0][1])), { area: 'pairing', text: 'Pairing loops at [hidden]', includeLog: true, errors: ['10:02 Upload failed: refused'] });
    assert.match(document.getElementById('bugReportStatus').textContent, /r\.zip \(2\.0 KB\)/);
    document.getElementById('reportIncludeLog').checked = false;
    document.getElementById('bugReportBtn').click();
    await new Promise(resolve => setTimeout(resolve, 0));
    assert.equal(sent[1][0], '', 'no log when unchecked');
    document.getElementById('bugSummaryBtn').click();
    await new Promise(resolve => setTimeout(resolve, 0));
    assert.deepEqual(copied, ['summary pairing']);
    document.getElementById('openIssueBtn').click();
    assert.deepEqual(opened, [true]);
  } finally {
    dom.window.close();
  }
});

test('A code on the PS5 screen: NW-102264 in detail, any other code in general, as typed', () => {
  const html = fs.readFileSync(path.join(__dirname, '../dist/ui/index.html'), 'utf8');
  const card = html.match(/<div id="ps5CodeCard"[\s\S]*?<p id="ps5CodeStatus"[^>]*><\/p>\s*<\/div>/)[0];
  const dom = new JSDOM(card);
  const help = require('../dist/ui/help.js');
  const errors = require('../dist/ui/ps5_errors.js');
  const shown = [];
  assert.equal(help.wirePs5Code({ ...errors, show: error => { shown.push([error.code, error.title]); return Promise.resolve(true); } }, dom.window.document), true);
  const input = dom.window.document.getElementById('ps5CodeInput');
  const explain = value => { input.value = value; dom.window.document.getElementById('ps5CodeBtn').click(); };
  explain(' nw-102264-3 ');
  explain('CE-30001-4');
  explain('hello');
  assert.deepEqual(shown.map(item => item[0]), ['NW-102264-3', 'CE-30001-4']);
  assert.match(shown[0][1], /after the power button step/);
  assert.equal(errors.lookupUrl(shown[1][0]), 'https://garlicsaves.com/tools/error-lookup?q=CE-30001-4&platform=all');
  assert.match(dom.window.document.getElementById('ps5CodeStatus').textContent, /Type the code as the PS5 shows it/);
  dom.window.close();
});

test('Help keeps "The PS5 is not found?" and "A code on the PS5 screen?" above the questions', () => {
  const html = fs.readFileSync(path.join(__dirname, '../dist/ui/index.html'), 'utf8');
  const help = html.slice(html.indexOf('<section id="helpPage"'));
  assert.ok(help.indexOf('id="networkCheckCard"') < help.indexOf('id="ps5CodeCard"'));
  assert.ok(help.indexOf('id="ps5CodeCard"') < help.indexOf('class="help-group"'));
});
