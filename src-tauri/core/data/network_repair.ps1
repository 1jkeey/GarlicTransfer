$ErrorActionPreference = 'Stop'
Get-NetConnectionProfile | Where-Object { $_.NetworkCategory -eq 'Public' } | ForEach-Object { Set-NetConnectionProfile -InterfaceIndex $_.InterfaceIndex -NetworkCategory Private }
Get-NetFirewallRule -DisplayName '@RULE@' -ErrorAction SilentlyContinue | Remove-NetFirewallRule
New-NetFirewallRule -DisplayName '@RULE@' -Direction Inbound -Action Allow -Protocol TCP -LocalPort @TCP@ -Profile Private,Public | Out-Null
New-NetFirewallRule -DisplayName '@RULE@' -Direction Inbound -Action Allow -Protocol UDP -LocalPort @UDP@ -Profile Private,Public | Out-Null
foreach ($filter in Get-NetFirewallApplicationFilter | Where-Object { $_.Program -match 'garlic' -and $_.Program -match 'python\.exe$' }) {
  $rule = $filter | Get-NetFirewallRule
  if ($rule.Action -eq 'Block' -or -not (Test-Path -LiteralPath $filter.Program)) { $rule | Remove-NetFirewallRule }
}
exit 0
