// "The PS5 is not found?" (Help): network checks and the Windows repair.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { JSDOM } = require('jsdom');
const check = require('../electron/network_check.cjs');

const ids = results => results.map(item => `${item.state}:${item.id}`);

test('cards: one home network is fine; a VPN, two networks or no IPv4 are named', () => {
  const home = { 'Wi-Fi': [{ family: 'IPv4', address: '192.168.1.20', netmask: '255.255.255.0', internal: false }] };
  assert.deepEqual(ids(check.cardChecks(check.cards(home))), ['ok:cards']);
  const vpn = { ...home, 'Tailscale': [{ family: 'IPv4', address: '100.64.0.3', netmask: '255.192.0.0', internal: false }] };
  assert.deepEqual(ids(check.cardChecks(check.cards(vpn))), ['warn:virtual', 'ok:cards']);
  const two = { ...home, Ethernet: [{ family: 'IPv4', address: '10.0.0.5', netmask: '255.255.255.0', internal: false }] };
  assert.deepEqual(ids(check.cardChecks(check.cards(two))), ['warn:cards']);
  const v6 = { 'Wi-Fi': [{ family: 'IPv6', address: '2001:db8::5', internal: false }] };
  assert.deepEqual(ids(check.cardChecks(check.cards(v6))), ['fail:ipv4']);
  assert.deepEqual(ids(check.cardChecks(check.cards({}))), ['fail:ipv4']);
});

test('a Chromebook Linux container and a PS5 on another network are explained', () => {
  const crostini = { eth0: [{ family: 'IPv4', address: '100.115.92.199', netmask: '255.255.255.240', internal: false }] };
  const results = check.cardChecks(check.cards(crostini), { ps5: '192.168.1.40' });
  assert.deepEqual(ids(results), ['fail:chromeos', 'ok:cards', 'fail:subnet']);
  assert.match(results[0].detail, /Port forwarding/);
  const home = { 'Wi-Fi': [{ family: 'IPv4', address: '192.168.1.20', netmask: '255.255.255.0', internal: false }] };
  assert.deepEqual(ids(check.cardChecks(check.cards(home), { ps5: '192.168.1.40' })), ['ok:cards', 'ok:subnet']);
});

test('reaching the PS5: answer, ping only (firewall) or nothing (isolation)', () => {
  assert.deepEqual(ids(check.reachChecks({ ps5: '192.168.1.40', answered: true })), ['ok:reach']);
  const firewall = check.reachChecks({ ps5: '192.168.1.40', pinged: true, answered: false });
  assert.equal(firewall[0].fix, 'repair');
  assert.match(firewall[0].title, /ping but not the app/);
  assert.match(check.reachChecks({ ps5: '192.168.1.40', pinged: false, answered: false })[0].detail, /isolation/);
  assert.deepEqual(check.reachChecks({ ps5: 'nope' }), []);
});

test('Windows: a block rule, missing rules, old folders and a Public network all lead to Repair', () => {
  const exists = file => !file.includes('3n34oku');
  const data = {
    portRule: false,
    profiles: [{ alias: 'Wi-Fi', category: 'Public' }],
    rules: [
      { program: 'C:\\Users\\me\\AppData\\Local\\GarlicTransfer\\portable\\3n34oku\\resources\\python\\python.exe', action: 'Allow', enabled: 'True' },
      { program: 'C:\\Users\\me\\AppData\\Local\\GarlicTransfer\\portable\\3n99new\\resources\\python\\python.exe', action: 'Block', enabled: 'True' },
      { program: 'C:\\Python312\\python.exe', action: 'Block', enabled: 'True' },
    ],
  };
  const results = check.windowsChecks(data, { exists });
  assert.deepEqual(ids(results), ['fail:blocked', 'warn:firewall', 'info:stale', 'warn:profile']);
  assert.match(results[0].title, /\(block rules: 1\)$/, 'only the app\'s python.exe counts');
  assert.ok(results.every(item => item.state === 'ok' || item.fix === 'repair' || item.id === 'stale'));
  const fixed = check.windowsChecks({ portRule: true, profiles: [{ alias: 'Wi-Fi', category: 'Private' }], rules: [] });
  assert.deepEqual(ids(fixed), ['ok:firewall', 'ok:profile']);
});

test('the Windows repair opens the configured ports, sets Private and never turns the firewall off', () => {
  const script = check.windowsRepairScript({ sourcePort: 1004, dataPort: 1005, discoveryPort: 1006 });
  assert.match(script, /-Protocol TCP -LocalPort 1004,1005/);
  assert.match(script, /-Protocol UDP -LocalPort 1006/);
  assert.match(script, /NetworkCategory Private/);
  assert.match(script, /\$rule\.Action -eq 'Block' -or -not \(Test-Path/);
  assert.doesNotMatch(script, /Set-NetFirewallProfile|-Enabled False/i);
  assert.match(check.windowsRepairScript({ sourcePort: 2004, dataPort: 2005, discoveryPort: 2006 }), /LocalPort 2004,2005[\s\S]*LocalPort 2006/);
});

test('macOS and Linux get the steps for their own firewall', () => {
  assert.deepEqual(ids(check.macChecks({ globalState: 'Firewall is enabled. (State = 1)' })), ['info:mac-local', 'info:mac-firewall']);
  assert.deepEqual(ids(check.macChecks({ globalState: 'Firewall is disabled. (State = 0)' })), ['info:mac-local', 'ok:mac-firewall']);
  assert.match(check.linuxChecks({ ufw: true })[0].detail, /ufw allow 1004:1005\/tcp/);
  assert.match(check.linuxChecks({ firewalld: true })[0].detail, /firewall-cmd/);
  assert.deepEqual(ids(check.linuxChecks({})), ['ok:linux-firewall']);
});

test('the Help card shows the results, offers Repair on Windows and copies a masked text', async () => {
  const html = fs.readFileSync(path.join(__dirname, '../electron/index.html'), 'utf8');
  const card = html.match(/<div id="networkCheckCard"[\s\S]*?<\/details>\s*<\/div>/)[0];
  const dom = new JSDOM(`<select id="consoleSelect"><option value="192.168.1.40" selected>PS5</option></select>${card}`);
  global.window = dom.window; global.document = dom.window.document;
  dom.window.GarlicPrivateText = require('../electron/private_text.js');
  try {
    delete require.cache[require.resolve('../electron/help.js')];
    const ui = require('../electron/help.js');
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
