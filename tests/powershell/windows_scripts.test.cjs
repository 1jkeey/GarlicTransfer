// PowerShell scripts of the Windows app, run with a real PowerShell.
// `npm test` runs this suite through scripts/test-powershell.cjs where
// PowerShell exists (Windows PowerShell on Windows, pwsh elsewhere); the CI
// runners of identity-check.yml all have it.
const test = require('node:test');
const assert = require('node:assert/strict');
const childProcess = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');

const executable = process.platform === 'win32'
  ? path.join(process.env.SystemRoot, 'System32/WindowsPowerShell/v1.0/powershell.exe') : 'pwsh';
const host = '192.168.0.220';
const adapter = {
  interfaceIndex: 12, interfaceAlias: 'Réseau sans fil', profile: 'Public', ipv6Enabled: false,
  ipv6BindingAvailable: true, ipv6SystemDisabled: false, linkLocalAddress: '',
};
const guid = '897a5788-8aad-46ca-871a-9023ac28dd62';

test('PowerShell can parse the packaged firewall and network workers', () => {
  const check = '$errors = $null; [void][Management.Automation.Language.Parser]::ParseInput([Console]::In.ReadToEnd(), [ref]$null, [ref]$errors); if ($errors) { throw ($errors -join "\n") }';
  for (const name of ['windows_firewall.ps1', 'windows_network.ps1']) {
    const source = fs.readFileSync(path.join(__dirname, '../../src-tauri/core/data', name), 'utf8');
    childProcess.execFileSync(executable, ['-NoProfile', '-NonInteractive', '-Command', check], { input: source });
  }
});

// Function PowerShell Fixture
function powershell(t, action, options = '') {
  const script = fs.readFileSync(path.join(__dirname, '../../src-tauri/core/data/windows_network.ps1'), 'utf8');
  const mockNetwork = `
    function Find-NetRoute { [PSCustomObject]@{InterfaceIndex=12} }
    function Get-NetAdapter { [PSCustomObject]@{ifIndex=12;Name='Test';InterfaceGuid='${guid}'} }
    function Get-NetConnectionProfile {
      [PSCustomObject]@{NetworkCategory=$category;Name=$networkName}
      if ($extraProfile) { [PSCustomObject]@{NetworkCategory='Private';Name='Other network'} }
    }
    function Set-NetConnectionProfile {
      param($InputObject, $NetworkCategory, [switch]$Confirm)
      if ($InputObject.Name -ne 'Home' -or $NetworkCategory -ne 'Private' -or $Confirm) { throw 'Wrong profile' }
      [Console]::WriteLine('profile-set')
    }
    function Get-NetAdapterBinding { if (!$missingBinding) { [PSCustomObject]@{Name='Test';Enabled=$bindingOn;ComponentID='ms_tcpip6'} } }
    function Get-NetIPAddress { if ($bindingOn) { [PSCustomObject]@{IPAddress='fe80::abcd'} } }
    function Get-ItemProperty { [PSCustomObject]@{DisabledComponents=$mask} }
    function Enable-NetAdapterBinding { throw 'IPv6 must only be changed by the user in Windows' }
    function New-ItemProperty { throw 'IPv6 registry settings must not be written' }
  `;
  const command = `$bindingOn=$true;$missingBinding=$false;$mask=0;$category='Public';$networkName='Home';$extraProfile=$false;${options}
${mockNetwork}
& {
${script}
} -ConsoleAddress '${host}' ${action}`;
  const result = childProcess.spawnSync(executable, ['-NoLogo', '-NoProfile', '-NonInteractive', '-Command', command],
    // A cold Windows PowerShell can take more than 15 s to start on a CI runner.
    { encoding: 'utf8', windowsHide: true, timeout: 60000 });
  if (result.error) throw result.error;
  return result;
}

test('PowerShell only reports IPv6 binding and registry state without enabling or repairing it', t => {
  const read = powershell(t, '');
  assert.equal(read.status, 0, read.stderr);
  assert.deepEqual(JSON.parse(read.stdout), { ...adapter, interfaceAlias: 'Test', interfaceGuid: guid,
    profileName: 'Home', ipv6Enabled: true, linkLocalAddress: 'fe80::abcd' });
  for (const [mask, disabled] of [[0, false], [16, true], [32, false], [255, true], [-1, true]]) {
    const read = powershell(t, '', `$mask=${mask};$bindingOn=$false`);
    assert.equal(read.status, 0, read.stderr);
    assert.equal(JSON.parse(read.stdout).ipv6SystemDisabled, disabled);
    assert.equal(JSON.parse(read.stdout).ipv6Enabled, false);
  }
  const missing = powershell(t, '', '$missingBinding=$true');
  assert.equal(missing.status, 0, missing.stderr);
  assert.equal(JSON.parse(missing.stdout).ipv6BindingAvailable, false);
  assert.notEqual(powershell(t, '-Enable').status, 0, 'The removed IPv6 modification action must not be accepted');
});

test('PowerShell guards profile changes against stale adapters, network names and managed profiles', t => {
  const action = `-NetworkCategory Private -ExpectedIndex 12 -ExpectedGuid '${guid}' -ExpectedProfileName Home`;
  const changed = powershell(t, action);
  assert.equal(changed.status, 0, changed.stderr);
  assert.equal(changed.stdout.trim(), 'profile-set');
  assert.equal(powershell(t, action, "$category='DomainAuthenticated'").status, 24);
  assert.equal(powershell(t, action, '$extraProfile=$true').status, 24);
  assert.equal(powershell(t, action, "$networkName='Different network'").status, 26);
  assert.equal(powershell(t, action.replace(guid, '00000000-0000-0000-0000-000000000001')).status, 20);
});
