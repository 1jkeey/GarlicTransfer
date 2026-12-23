#!/usr/bin/env node
// Run tests/powershell with a real PowerShell: Windows PowerShell on Windows,
// pwsh (PowerShell 7) elsewhere. Without PowerShell the suite cannot run; it
// says so instead of reporting skipped tests. CI (identity-check.yml) runs it
// on Windows, the only system that uses these scripts.
const { spawnSync } = require('node:child_process');
const path = require('node:path');

const root = path.resolve(__dirname, '..');
const executable = process.platform === 'win32'
  ? path.join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'WindowsPowerShell', 'v1.0', 'powershell.exe') : 'pwsh';
const probe = spawnSync(executable, ['-NoLogo', '-NoProfile', '-NonInteractive', '-Command', '$PSVersionTable.PSVersion.ToString()'],
  { encoding: 'utf8', windowsHide: true });
if (probe.error || probe.status !== 0) {
  if (process.env.CI) {
    console.error(`PowerShell (${executable}) is required in CI.`);
    process.exit(1);
  }
  console.log('PowerShell tests: PowerShell is not installed here; they run in CI (identity-check.yml).');
  process.exit(0);
}
console.log(`PowerShell tests with PowerShell ${probe.stdout.trim()}`);
const result = spawnSync(process.execPath, ['--test', 'tests/powershell/windows_scripts.test.cjs'], { cwd: root, stdio: 'inherit' });
process.exit(result.status ?? 1);
