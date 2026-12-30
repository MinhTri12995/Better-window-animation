# Installs the current release build over the running copy; settings stay.
$built = Join-Path (Split-Path $PSScriptRoot) 'target\rel\release\lumen.exe'
$new = "$env:LOCALAPPDATA\Programs\Lumen\lumen.exe"
Remove-Item Env:LUMEN_DATA -ErrorAction SilentlyContinue
$p = Start-Process $built -ArgumentList '--install' -PassThru
if (-not $p.WaitForExit(20000)) { 'The installer hangs.'; exit 1 }
Start-Sleep 4
$same = (Get-FileHash $new).Hash -eq (Get-FileHash $built).Hash
"new version in place: $same, processes: $(@(Get-Process lumen -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $new }).Count)"
'DONE'
