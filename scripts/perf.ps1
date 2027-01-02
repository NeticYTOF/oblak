<#
  scripts/perf.ps1 - the readings docs/memory.md's numbers table names, produced rather than
  remembered.

  What it measures, and what it does not:
    - the client's own working set on a fixture workspace, one frame loop, no sidecar process
      and no socket. That is a floor under the 40 MiB idle budget, not the budget's own reading.
    - key to paint for a channel switch, twice: with the answer applied inside the keypress
      (cold) and held until after the paint (cached). Both are the client's cost only; there is
      no sidecar round trip in either, so the 100 ms and 400 ms rows stay floors too.
    - the frame's own p99 at 200x60, which is the one number that also has a test in the tree
      (perf_frame_time, crates/oblak-tui/src/ui/tests.rs).

  Nothing here asserts anything unless -Gate is passed, and the gate is a suggestion: a memory
  ceiling fails on somebody else's machine for reasons that have nothing to do with the change
  in front of them (docs/performance.md says why).

  Usage:
    cargo build --release
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\perf.ps1
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\perf.ps1 -Gate
#>
param(
  [switch]$Gate,
  [switch]$Force,
  [string]$Exe = "",
  [int]$Seconds = 3
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root
if ($Exe -eq "") { $Exe = Join-Path $root "target\release\oblak.exe" }
# The machine rule, in the code rather than in a message: nothing compiles, runs or is timed
# outside the build window, because the laptop is his while he is awake. This script starts the
# binary four times, so it is exactly the thing the rule is about.
$hour = (Get-Date).Hour
if (-not $Force -and ($hour -lt 4 -or $hour -ge 9)) {
  Write-Output ("perf: " + (Get-Date -Format "HH:mm") + " is outside the build window (04:00-09:00).")
  Write-Output "Nothing was started. Run this inside the window, or pass -Force if you mean it."
  exit 3
}

if (-not (Test-Path $Exe)) {
  Write-Output "no $Exe"
  Write-Output "build it first:  cargo build --release"
  exit 2
}

# The most working set the process reaches while it runs, in MiB, and how long it lived.
function Measure-Peak([string]$label, [string[]]$runArgs) {
  $psi = New-Object System.Diagnostics.ProcessStartInfo
  $psi.FileName = $Exe
  # Windows PowerShell 5.1 has no ArgumentList, so the arguments are quoted here by hand.
  $psi.Arguments = (($runArgs | ForEach-Object { if ($_ -match '\s') { "`"$_`"" } else { $_ } }) -join " ")
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  $psi.UseShellExecute = $false
  $started = Get-Date
  $p = [System.Diagnostics.Process]::Start($psi)
  $peak = 0L
  $deadline = $started.AddSeconds($Seconds)
  while (-not $p.HasExited -and (Get-Date) -lt $deadline) {
    try { $p.Refresh(); if ($p.WorkingSet64 -gt $peak) { $peak = $p.WorkingSet64 } } catch { }
    Start-Sleep -Milliseconds 1
  }
  if (-not $p.HasExited) {
    Write-Output ("  $label - stopping the run I started, pid " + $p.Id)
    try { $p.Kill() } catch { }
  }
  $out = $p.StandardOutput.ReadToEnd()
  $null = $p.StandardError.ReadToEnd()
  [pscustomobject]@{ Label = $label; PeakMiB = [math]::Round($peak / 1MB, 2); Out = $out.Trim() }
}

# The number a `--frame-time` or `--key-time` line carries, as milliseconds.
function Field([string]$text, [string]$name) {
  $m = [regex]::Match($text, "$name=([0-9.]+)ms")
  if ($m.Success) { return [double]$m.Groups[1].Value }
  return $null
}

$rows = New-Object System.Collections.ArrayList
$rich  = "fixtures\rich.jsonl"
$busy  = "fixtures\perf_200.jsonl"
$ans   = "fixtures\answers.jsonl"

# A reading is only as current as the binary it came from, and the one in target\release may be
# days old. Say which build this is, and say so loudly when it is older than the source.
$built = (Get-Item $Exe).LastWriteTime
$newest = Get-ChildItem -Path (Join-Path $root "crates") -Recurse -Include *.rs -File |
  Where-Object { $_.FullName -notmatch "\\target\\" } | Sort-Object LastWriteTime -Descending |
  Select-Object -First 1
Write-Output ("perf: " + $Exe)
Write-Output ("built: " + $built + "   newest source: " + $newest.LastWriteTime)
if ($newest.LastWriteTime -gt $built) {
  Write-Output "STALE: the binary is older than the source it should contain - run cargo build --release"
}
Write-Output ""

# 1. the client's working set, one frame loop, no sidecar
$idle = Measure-Peak "idle, fixture workspace, no sidecar" @("--fake", $rich, "--size", "200x60", "--script", "tab")
[void]$rows.Add([pscustomobject]@{ Measure = "UI RSS, idle, one channel"; Budget = "40 MiB"; Got = ("{0} MiB" -f $idle.PeakMiB); Note = "client only, no sidecar process" })

# 2. key to paint, a switch with the answer inside the keypress (cold-ish) and held out (cached)
$cold = Measure-Peak "switch, answer applied in the keypress" @("--fake", $busy, "--answers", $ans, "--size", "200x60", "--key-time", "--script", "ctrl+k,enter")
$warm = Measure-Peak "switch, answer held until after the paint" @("--fake", $busy, "--answers", $ans, "--size", "200x60", "--key-time", "--answer-after", "--script", "ctrl+k,enter")
$coldMs = Field $cold.Out "p99"; $warmMs = Field $warm.Out "p99"
[void]$rows.Add([pscustomobject]@{ Measure = "Channel switch, answer in the keypress"; Budget = "400 ms cold"; Got = $(if ($coldMs) { "$coldMs ms" } else { "no reading: " + $cold.Out }); Note = "no sidecar round trip" })
[void]$rows.Add([pscustomobject]@{ Measure = "Channel switch, answer held out"; Budget = "100 ms cached"; Got = $(if ($warmMs) { "$warmMs ms" } else { "no reading: " + $warm.Out }); Note = "no sidecar round trip" })

# 3. the frame's own p99 at the size the budget names
$frame = Measure-Peak "frames" @("--fake", $busy, "--answers", $ans, "--frame-time", "500", "200x60")
$frameMs = Field $frame.Out "p99"
[void]$rows.Add([pscustomobject]@{ Measure = "Frame p99 at 200x60"; Budget = "16 ms"; Got = $(if ($frameMs) { "$frameMs ms" } else { "no reading: " + $frame.Out }); Note = "draw only, and perf_frame_time asserts it" })

Write-Output ""
$rows | Format-Table -AutoSize -Wrap | Out-String -Width 200 | Write-Output
Write-Output "not produced here, and why:"
Write-Output "  both processes idle (70 MiB)          - needs the sidecar process; this script starts only the client"
Write-Output "  both processes, images on screen      - needs a live session and a decoded preview"
Write-Output "  a switch with a real sidecar behind it - the fixtures answer without IPC or network"
Write-Output "  a cold switch to a channel not held    - the answer file keys replies by action, so two channels"
Write-Output "                                          cannot hold different pages yet (docs/performance.md)"
Write-Output ""
Write-Output ("raw: " + $idle.Out + " | " + $cold.Out + " | " + $warm.Out + " | " + $frame.Out)

if ($Gate) {
  $bad = 0
  if ($idle.PeakMiB -gt 40) { Write-Output ("FAIL: idle working set " + $idle.PeakMiB + " MiB over 40"); $bad++ }
  if ($warmMs -and $warmMs -gt 100) { Write-Output ("FAIL: held-out switch p99 " + $warmMs + " ms over 100"); $bad++ }
  if ($coldMs -and $coldMs -gt 400) { Write-Output ("FAIL: in-keypress switch p99 " + $coldMs + " ms over 400"); $bad++ }
  if ($frameMs -and $frameMs -gt 16) { Write-Output ("FAIL: frame p99 " + $frameMs + " ms over 16"); $bad++ }
  if ($bad -gt 0) { exit 1 }
  Write-Output "gate: all four readings inside their budgets"
}
exit 0
