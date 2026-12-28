#!/usr/bin/env node
// Run the Python test suites with whichever interpreter name exists
// (python3 on Linux and macOS, python on Windows).
const { spawnSync } = require('node:child_process');
const path = require('node:path');

const root = path.resolve(__dirname, '..');
const suites = process.argv.includes('--worker')
  ? ['poc/local_worker/tests']
  : ['tests'];
const candidates = process.platform === 'win32' ? ['python', 'py', 'python3'] : ['python3', 'python'];
const python = candidates.find(name => spawnSync(name, ['--version'], { stdio: 'ignore' }).status === 0);
if (!python) {
  console.error('Python 3.10 or newer is required to run the backend tests.');
  process.exit(1);
}
let status = 0;
for (const suite of suites) {
  const result = spawnSync(python, ['-m', 'unittest', 'discover', '-s', suite, '-p', 'test_*.py'], { cwd: root, stdio: 'inherit' });
  status ||= result.status ?? 1;
}
process.exit(status);
