# The merge-artifact sweep, made mechanical: the classes a merge creates and a compiler finds
# first, checked without compiling so it can run at any hour. Exits 1 on any fault.
$ErrorActionPreference = "Stop"
Set-Location "C:\Github Code etc v2\oblak-instinct"
$faults = 0

# 1. Every file in a crate's src is declared by its lib.rs or is main.rs/lib.rs.
foreach ($crate in Get-ChildItem -Path "crates" -Directory) {
  $src = Join-Path $crate.FullName "src"
  if (-not (Test-Path $src)) { continue }
  $lib = Join-Path $src "lib.rs"
  if (-not (Test-Path $lib)) { continue }
  $declared = @{}
  foreach ($m in [regex]::Matches((Get-Content -Raw $lib), '(?m)^\s*(pub )?mod ([a-z0-9_]+);')) { $declared[$m.Groups[2].Value] = $true }
  $files = @(Get-ChildItem -Path $src -Filter *.rs | Where-Object { $_.Name -notin @("lib.rs", "main.rs") })
  foreach ($f in $files) {
    $name = [System.IO.Path]::GetFileNameWithoutExtension($f.Name)
    if (-not $declared.ContainsKey($name)) { Write-Output ("UNDECLARED " + $crate.Name + "/" + $f.Name); $script:faults++ }
  }
  foreach ($d in Get-ChildItem -Path $src -Directory) {
    if (-not $declared.ContainsKey($d.Name)) { Write-Output ("UNDECLARED " + $crate.Name + "/" + $d.Name + "/"); $script:faults++ }
  }
  foreach ($m in $declared.Keys) {
    $hit = (Test-Path (Join-Path $src ($m + ".rs"))) -or (Test-Path (Join-Path $src $m))
    if (-not $hit) { Write-Output ("MISSING " + $crate.Name + ": mod " + $m + " has no file"); $script:faults++ }
  }
  Write-Output ("modules " + $crate.Name + ": declared " + $declared.Count + ", files " + $files.Count)
}

# 2. A Go type declared twice in package main.
$seen = @{}
foreach ($f in Get-ChildItem -Path "sidecar" -Filter *.go | Where-Object { $_.Name -notmatch "_test" }) {
  $b = Get-Content -Raw $f.FullName
  foreach ($m in [regex]::Matches($b, '(?m)^type ([A-Za-z0-9_]+) ')) {
    $n = $m.Groups[1].Value
    if ($seen.ContainsKey($n)) { Write-Output ("DUPLICATE " + $n + " in " + $seen[$n] + " and " + $f.Name); $script:faults++ }
    else { $seen[$n] = $f.Name }
  }
}
Write-Output ("go types: " + $seen.Count)

# 3. A platform file without a build tag.
foreach ($f in Get-ChildItem -Path "sidecar" -Filter *.go | Where-Object { $_.Name -match "_(windows|other|linux|darwin)\.go$" }) {
  $head = (Get-Content -Raw $f.FullName).Substring(0, [Math]::Min(200, (Get-Content -Raw $f.FullName).Length))
  if ($head -notmatch "//go:build") { Write-Output ("NO TAG " + $f.Name); $script:faults++ }
}

Write-Output ("FAULTS " + $faults)
if ($faults -gt 0) { exit 1 }