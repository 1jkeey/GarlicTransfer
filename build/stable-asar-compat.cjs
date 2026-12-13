// Build-only adapter: ASAR 3.4.1 expects callback glob and callable minimatch,
// but our audited overrides deliberately use their modern promise/named APIs.
const fs = require('node:fs');
const path = require('node:path');
const { createRequire } = require('node:module');
const builderRequire = createRequire(require.resolve('app-builder-lib'));
const asarRoot = path.dirname(builderRequire.resolve('@electron/asar/package.json'));
const asarRequire = createRequire(path.join(asarRoot, 'package.json'));
if (asarRequire('./package.json').version !== '3.4.1') {
  throw new Error('Re-evaluate ASAR compatibility adapter for the new version');
}
function replace(file, before, after) {
  const target = path.join(asarRoot, 'lib', file);
  const source = fs.readFileSync(target, 'utf8');
  if (source.includes(after)) return;
  if (!source.includes(before)) throw new Error('Unexpected ASAR source: ' + target);
  fs.writeFileSync(target, source.replace(before, after));
}
replace('crawlfs.js', 'const glob = (0, util_1.promisify)(glob_1.glob);', 'const glob = glob_1.glob;');
replace('asar.js', 'const minimatch_1 = __importDefault(require("minimatch"));', 'const minimatch_1 = { default: require("minimatch").minimatch };');
console.log('Stable ASAR compatibility adapter applied');
