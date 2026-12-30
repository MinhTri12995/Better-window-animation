# Builds the file people download: no path of this PC inside, and a name that makes it install itself.
$root = Split-Path $PSScriptRoot
$home2 = $env:USERPROFILE
$env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$home2=~", "--remap-path-prefix=$root=." -join [char]0x1f
$env:CARGO_TARGET_DIR = "$root\target\publish"
Push-Location $root
cargo build --release
$ok = $LASTEXITCODE -eq 0
Pop-Location
if (-not $ok) { exit 1 }
$exe = "$root\target\publish\Lumen-Setup.exe"
Copy-Item "$root\target\publish\release\lumen.exe" $exe -Force
$text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($exe))
if ($text.IndexOf((Split-Path $env:USERPROFILE -NoQualifier), [StringComparison]::OrdinalIgnoreCase) -ge 0) { 'A personal path is still inside.'; exit 1 }
"$((Get-FileHash $exe).Hash.ToLower())  Lumen-Setup.exe"
