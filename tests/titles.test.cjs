const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const zlib = require('node:zlib');
const { LIST, names } = require('../scripts/compress-titles.cjs');

test('the title list of the app follows the PS4 and PS5 lists', () => {
  const list = zlib.gunzipSync(fs.readFileSync(LIST)).toString('utf8');
  assert.ok(list === names(), 'run node scripts/compress-titles.cjs');
  assert.match(list, /^CUSA00900\tBloodborne/m);
  assert.ok(list.split('\n').length > 20000);
});
