try {
  $process = Start-Process -FilePath (Join-Path $PSHOME 'powershell.exe') -Verb RunAs -WindowStyle Hidden -Wait -PassThru -ErrorAction Stop -ArgumentList '-NoLogo','-NoProfile','-NonInteractive','-EncodedCommand','@ACTION@'
  if ($process.ExitCode -in @(20,24,26)) { exit $process.ExitCode }
  if ($process.ExitCode -ne 0) { exit 22 }
} catch {
  $cause = $_.Exception
  while ($cause) {
    if ($cause.NativeErrorCode -eq 1223 -or ($cause.HResult -band 0xffff) -eq 1223) { exit 21 }
    $cause = $cause.InnerException
  }
  exit 22
}
