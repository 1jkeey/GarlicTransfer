$ErrorActionPreference = 'SilentlyContinue'
$rules = @()
foreach ($filter in Get-NetFirewallApplicationFilter | Where-Object { $_.Program -match 'python\.exe$' -or $_.Program -match 'garlic' }) {
  $rule = $filter | Get-NetFirewallRule
  if ($rule.Direction -ne 'Inbound') { continue }
  $rules += [pscustomobject]@{ program = [string]$filter.Program; action = [string]$rule.Action; enabled = [string]$rule.Enabled; profile = [string]$rule.Profile }
}
$byName = Get-NetFirewallRule -DisplayName '@RULE@' | Select-Object -First 1
$profiles = Get-NetConnectionProfile | ForEach-Object { [pscustomobject]@{ alias = [string]$_.InterfaceAlias; category = [string]$_.NetworkCategory } }
[pscustomobject]@{ rules = @($rules); portRule = [bool]$byName; profiles = @($profiles) } | ConvertTo-Json -Depth 4 -Compress
