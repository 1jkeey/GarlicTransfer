// Writes src-tauri/core/data/texts.json: the few texts the backend shows
// itself (system windows, notifications), in every language. After
// `npm run build:ui`:
//
//   node scripts/backend-texts.cjs            write the file
//   node scripts/backend-texts.cjs --check    fail if it is not up to date
const fs = require('node:fs');
const path = require('node:path');

const root = path.join(__dirname, '..');
const target = path.join(root, 'src-tauri/core/data/texts.json');
const i18n = require('../dist/ui/i18n.js');
globalThis.GarlicI18n = i18n;
const locales = fs.readdirSync(path.join(root, 'dist/ui/locales'));
for (const file of locales) require(`../dist/ui/locales/${file}`);

// The texts of the Rust sources.
function keys(folder = path.join(root, 'src-tauri')) {
  return fs.readdirSync(folder, { withFileTypes: true }).filter(entry => !['target', 'gen'].includes(entry.name)).flatMap(entry => {
    const full = path.join(folder, entry.name);
    if (entry.isDirectory()) return keys(full);
    if (!entry.name.endsWith('.rs')) return [];
    return [...fs.readFileSync(full, 'utf8').matchAll(/"((?:[^"\\]|\\.)+)"/g)].map(match => match[1].replace(/\\\n\s*/g, '').replace(/\\(.)/g, '$1'));
  });
}

const wanted = [...new Set(keys())].sort();
const texts = {};
for (const file of locales.sort()) {
  const language = file.replace(/\.js$/, '');
  i18n.setLanguage(language);
  texts[language] = Object.fromEntries(wanted.map(key => [key, i18n.t(key)]).filter(([key, text]) => text !== key));
}
const data = `${JSON.stringify(texts, null, 1)}\n`;
if (!process.argv.includes('--check')) fs.writeFileSync(target, data);
else if (!fs.existsSync(target) || fs.readFileSync(target, 'utf8') !== data) {
  console.error('src-tauri/core/data/texts.json is out of date: node scripts/backend-texts.cjs');
  process.exit(1);
}
