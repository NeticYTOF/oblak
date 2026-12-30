<#
  The readings docs/performance.md records, from the command line that produced them.

  Two numbers per run: wall time from process start to exit, and the peak working set sampled
  every millisecond while the process lived. The sampler matters: a one-frame run can exit
  between samples, which is why -Frames draws a hundred frames instead of one (review-log 739).

  From the repository root:

    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\perf.ps1
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\perf.ps1 -Frames 100 -Runs 3

  -Frames 0 uses --dump-frame, which is the 26 dec method and is too short to sample reliably.
#>
param(
    [string]$Root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path,
    [string]$Exe = "target\release\oblak.exe",
    [string[]]$Fixtures = @("perf_0", "perf_200", "perf_2000"),
    [int]$Runs = 5,
    [int]$Frames = 0,
    [string]$Size = "80x20"
)

$exe = Join-Path $Root $Exe
if (-not (Test-Path $exe)) {
    Write-Error "no binary at $exe - run cargo build --release first"
    exit 1
}
$mode = if ($Frames -gt 0) { @("--frame-time", "$Frames", $Size) } else { @("--dump-frame", $Size) }
$out = Join-Path $env:TEMP "oblak-perf.out"

Write-Output "exe    $exe"
Write-Output "args   $($mode -join ' ')"
Write-Output "runs   $Runs"
Write-Output ""

foreach ($f in $Fixtures) {
    $fixture = Join-Path $Root "fixtures\$f.jsonl"
    if (-not (Test-Path $fixture)) {
        Write-Output "$f : no fixture at $fixture"
        continue
    }
    $wall = @()
    $peak = @()
    for ($i = 0; $i -lt $Runs; $i++) {
        $sw = [Diagnostics.Stopwatch]::StartNew()
        $p = Start-Process -FilePath $exe `
            -ArgumentList (@("--fake", "fixtures\$f.jsonl") + $mode) `
            -PassThru -WindowStyle Hidden -WorkingDirectory $Root -RedirectStandardOutput $out
        $top = 0
        while (-not $p.HasExited) {
            try {
                $p.Refresh()
                if ($p.WorkingSet64 -gt $top) { $top = $p.WorkingSet64 }
            } catch { }
            Start-Sleep -Milliseconds 1
        }
        $sw.Stop()
        $wall += [math]::Round($sw.Elapsed.TotalMilliseconds, 1)
        $peak += [math]::Round($top / 1MB, 2)
    }
    Write-Output "$f : wall ms $($wall -join ', ') | peak MiB $($peak -join ', ')"
}
