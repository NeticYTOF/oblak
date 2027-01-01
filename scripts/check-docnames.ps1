$ErrorActionPreference = "Stop"
Set-Location "C:\Github Code etc v2\oblak-instinct"
$names = @{}
foreach ($f in Get-ChildItem docs\*.md) {
  $text = Get-Content -Raw $f.FullName
  foreach ($m in [regex]::Matches($text, '`(test_[a-z0-9_]+|[Tt]est[A-Z][A-Za-z0-9_]+)`')) {
    $n = $m.Groups[1].Value
    if (-not $names.ContainsKey($n)) { $names[$n] = @() }
    if ($names[$n] -notcontains $f.Name) { $names[$n] += $f.Name }
  }
}
$hay = ""
foreach ($p in @("crates\*\src\*.rs","crates\*\src\**\*.rs","crates\*\tests\*.rs","sidecar\*.go")) {
  Get-ChildItem -Path $p -ErrorAction SilentlyContinue | ForEach-Object { $hay += (Get-Content -Raw $_.FullName) }
}
$missing = @()
foreach ($n in ($names.Keys | Sort-Object)) {
  if ($hay -notmatch [regex]::Escape($n)) { $missing += ($n + " <- " + ($names[$n] -join ",")) }
}
"NAMES: " + $names.Count
if ($missing.Count -eq 0) { "all present" } else { "MISSING:"; $missing }
