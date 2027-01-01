# balance.ps1 - every Rust file's braces, counted properly.
#
# A merge that loses a brace produces a file that cannot parse, and the compiler says so in one
# second. This says it without a compiler, which is the only way to see it during the day.
#
# It is not a parser. Strings, char literals, lifetimes, line comments and block comments are
# skipped so their braces do not count; everything else is counted. A file whose depth ends
# anywhere but zero, or which closes more than it opened at any line, is printed.
#
#   .\scripts\balance.ps1            # the tree this file is in
#   .\scripts\balance.ps1 -Root C:\path\to\repo
#
# Exit code is the number of files that do not balance.

param([string]$Root = '')

$ErrorActionPreference = 'Stop'
if ($Root -eq '') { $Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path }

function Measure-Braces($path) {
    # A raw string can span lines (lib.rs's protocol fixtures do), and a line-at-a-time scanner
    # reads its braces as code. They go first, whole, with the same dotall rule the compiler uses.
    $raw = [regex]::Replace([System.IO.File]::ReadAllText($path), '(?s)(?<![A-Za-z0-9_])(?:b?r)(#*)".*?"\1', '""')
    $lines = $raw -split "`r?`n"
    $depth = 0
    $inBlock = $false
    $bad = @()
    for ($n = 0; $n -lt $lines.Count; $n++) {
        $line = $lines[$n]
        $i = 0
        $inStr = $false
        while ($i -lt $line.Length) {
            $c = $line[$i]
            if ($inBlock) {
                if ($c -eq '*' -and $i + 1 -lt $line.Length -and $line[$i + 1] -eq '/') { $inBlock = $false; $i += 2; continue }
                $i++; continue
            }
            if ($inStr) {
                if ($c -eq '\') { $i += 2; continue }
                if ($c -eq '"') { $inStr = $false }
                $i++; continue
            }
            if ($c -eq '/' -and $i + 1 -lt $line.Length -and $line[$i + 1] -eq '/') { break }
            if ($c -eq '/' -and $i + 1 -lt $line.Length -and $line[$i + 1] -eq '*') { $inBlock = $true; $i += 2; continue }
            if ($c -eq '"') { $inStr = $true; $i++; continue }
            if ($c -eq "'") {
                if ($i + 2 -lt $line.Length -and $line[$i + 2] -eq "'") { $i += 3; continue }
                if ($i + 1 -lt $line.Length -and $line[$i + 1] -eq '\') {
                    $j = $i + 2
                    while ($j -lt $line.Length -and $line[$j] -ne "'") { $j++ }
                    $i = $j + 1; continue
                }
                $i++; continue
            }
            if ($c -eq '{') { $depth++ }
            if ($c -eq '}') { $depth--; if ($depth -lt 0) { $bad += ($n + 1) } }
            $i++
        }
    }
    return @($depth, ($bad -join ','))
}

$files = Get-ChildItem (Join-Path $Root 'crates') -Recurse -Filter '*.rs'
$broken = 0
foreach ($f in $files) {
    $r = Measure-Braces $f.FullName
    if ($r[0] -ne 0 -or $r[1] -ne '') {
        $broken++
        Write-Host ("FAIL  " + $f.FullName.Replace($Root, '') + "  ends at " + $r[0] + "  closes early at " + $(if ($r[1]) { $r[1] } else { '-' })) -ForegroundColor Red
    }
}
Write-Host ("balance: " + $files.Count + " files, " + $broken + " that do not balance")
exit $broken
