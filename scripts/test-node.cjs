#!/usr/bin/env node
// Runs the Node tests with one test file per CPU core (at least 2), then
// warns about test files slower than 15 s so slowness does not creep back.
//   node scripts/test-node.cjs            all tests
//   node scripts/test-node.cjs --changed  only the tests touching files
//                                         changed since the last commit
const { spawnSync, execFileSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { pathToFileURL } = require('node:url');

const ROOT = path.join(__dirname, '..');
const TESTS = path.join(ROOT, 'tests');
const SLOW_MS = 15000;

// Function = All Test Files
function allTestFiles() {
  return fs.readdirSync(TESTS)
    .filter(name => name.endsWith('.test.cjs'))
    .sort()
    .map(name => path.join('tests', name));
}

// Function = Changed Test Files
// A test runs when it is itself changed or names a changed source file
// (its base name, for example "garlic_stats_view" for src/garlic_stats_view.ts).
function changedTestFiles() {
  const out = execFileSync('git', ['status', '--porcelain'], { cwd: ROOT, encoding: 'utf8' });
  const changed = out.split('\n').map(line => line.slice(3).trim()).filter(Boolean)
    .map(file => file.includes(' -> ') ? file.split(' -> ')[1] : file);
  const stems = changed.filter(file => /\.([cm]?[jt]s|py|html|css)$/.test(file))
    .map(file => path.basename(file).replace(/\.[^.]+$/, '').replace(/\.test$/, ''));
  return allTestFiles().filter(test => {
    if (changed.includes(test.split(path.sep).join('/'))) return true;
    const text = fs.readFileSync(path.join(ROOT, test), 'utf8');
    return stems.some(stem => text.includes(stem));
  });
}

// Function = Concurrency
function concurrency() {
  const cores = typeof os.availableParallelism === 'function' ? os.availableParallelism() : os.cpus().length;
  return Math.max(2, cores);
}

const files = process.argv.includes('--changed') ? changedTestFiles() : allTestFiles();
if (!files.length) {
  console.log('No test touches the changed files.');
  process.exit(0);
}
const report = path.join(os.tmpdir(), `garlic-test-times-${process.pid}.json`);
const result = spawnSync(process.execPath, [
  '--test', `--test-concurrency=${concurrency()}`,
  '--test-reporter=spec', '--test-reporter-destination=stdout',
  // A file:// URL: on Windows Node reads "D:\\…" as a URL with the scheme "d:".
  `--test-reporter=${pathToFileURL(path.join(__dirname, 'test-times-reporter.mjs')).href}`, `--test-reporter-destination=${report}`,
  ...files,
], { cwd: ROOT, stdio: 'inherit' });

try {
  const times = JSON.parse(fs.readFileSync(report, 'utf8'));
  // account_flow.cases.cjs runs in 4 parallel parts: its total is not one wait.
  const slow = Object.entries(times).filter(([file, ms]) => ms > SLOW_MS && file.endsWith('.test.cjs')).sort((a, b) => b[1] - a[1]);
  for (const [file, ms] of slow) {
    console.warn(`Warning: ${path.relative(ROOT, file)} took ${(ms / 1000).toFixed(1)} s (over ${SLOW_MS / 1000} s). Split it or make it faster.`);
  }
} catch {
  // No times written (the run stopped early): the exit code below says why.
} finally {
  fs.rmSync(report, { force: true });
}
process.exit(result.status ?? 1);
