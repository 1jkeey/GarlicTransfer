#!/usr/bin/env node
// Writes data/titles.tsv.gz, the only list the app carries: one name for each
// title ID, from data/PS5_Titles.tsv and data/PS4_Titles.tsv.
// Run after a title list changes: node scripts/compress-titles.cjs
const fs = require('node:fs');
const path = require('node:path');
const zlib = require('node:zlib');

const DATA = path.join(__dirname, '..', 'data');
const LIST = path.join(DATA, 'titles.tsv.gz');

// Function = Names
function names() {
  const found = new Map();
  for (const list of ['PS5_Titles.tsv', 'PS4_Titles.tsv']) {
    for (const line of fs.readFileSync(path.join(DATA, list), 'utf8').split(/\r?\n/).slice(1)) {
      const [id, , name] = line.split('\t');
      if (id && name) found.set(id.split('_')[0].toUpperCase(), name);
    }
  }
  return [...found].sort(([a], [b]) => (a < b ? -1 : 1)).map(([id, name]) => `${id}\t${name}\n`).join('');
}

if (require.main === module) {
  fs.writeFileSync(LIST, zlib.gzipSync(names(), { level: 9 }));
  console.log(`titles.tsv.gz written, ${Math.round(fs.statSync(LIST).size / 1024)} KB`);
}

module.exports = { LIST, names };
