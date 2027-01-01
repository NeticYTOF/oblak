# balance.ps1 - two faults a compiler would catch, caught without one.
#
#   1. braces that do not balance. A merge that loses one produces a file that cannot parse.
#   2. a quoted key inside a call's argument list - `"kind": "users",` sitting between a command
#      name and its json. Six of those were in main.rs and each was a syntax error. A quoted key
#      belongs in a brace, never in a call.
#
# Neither is a parser: strings, raw strings, char literals, lifetimes and comments are skipped so
# their brackets and quotes do not count. Everything else is counted.
#
#   .\scripts\balance.ps1              # the tree this file is in
#   .\scripts\balance.ps1 -Root C:\path\to\repo
#
# Exit code is the number of faults, so a gate can run it and read the number.

param([string]$Root = '')

$ErrorActionPreference = 'Stop'
if ($Root -eq '') { $Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path }

# A raw string can span lines, so it goes first, whole. It only starts where a token starts:
# `for "..."` is not one, and treating it as one swallows real code.
function Strip-Raw($text) {
    return [regex]::Replace($text, '(?s)(?<![A-Za-z0-9_])(?:b?r)(#*)".*?"\1', '""')
}

function Measure-Braces($path) {
    $lines = (Strip-Raw ([System.IO.File]::ReadAllText($path))) -split "`r?`n"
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
                $i++; continue
            }
            if ($c -eq '{') { $depth++ }
            if ($c -eq '}') { $depth--; if ($depth -lt 0) { $bad += ($n + 1) } }
            $i++
        }
    }
    return @($depth, ($bad -join ','))
}

function Find-StrayKeys($path) {
    $lines = (Strip-Raw ([System.IO.File]::ReadAllText($path))) -split "`r?`n"
    $stack = New-Object System.Collections.Generic.List[string]
    $inBlock = $false
    $hits = @()
    for ($n = 0; $n -lt $lines.Count; $n++) {
        $line = $lines[$n]
        if (-not $inBlock -and $line -match '^\s*"[a-z_0-9]+"\s*:' -and $stack.Count -gt 0 -and $stack[$stack.Count - 1] -eq '(') {
            $hits += ($n + 1)
        }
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
                $i++; continue
            }
            if ($c -eq '(' -or $c -eq '[' -or $c -eq '{') { $stack.Add($c) }
            if (($c -eq ')' -or $c -eq ']' -or $c -eq '}') -and $stack.Count -gt 0) { $stack.RemoveAt($stack.Count - 1) }
            $i++
        }
    }
    return $hits
}


# --- 4. a .rs file nothing declares -------------------------------------------------
#
# Rust compiles a file only if its parent module says `mod name;`. A file with no such line is
# not part of the crate: it is text. Five of those turned up in src/ui/ in one night, 68 KB with
# 15 tests in it, and nothing said so. They are named here as exceptions because they are work
# waiting for the UI pass (docs/ui-uncompiled.md), not because they are fine.
$undeclaredOk = @(
    'crates\oblak-tui\src\ui\card.rs',
    'crates\oblak-tui\src\ui\side.rs',
    'crates\oblak-tui\src\ui\talk.rs',
    'crates\oblak-tui\src\ui\write.rs',
    'crates\oblak-tui\src\ui\tests.rs'
)

function Test-Declared($file, $root) {
    $name = $file.Name
    if ($name -in @('lib.rs', 'main.rs', 'mod.rs')) { return $true }
    if ($file.Directory.Name -eq 'tests' -or $file.Directory.Name -eq 'examples') { return $true }    $stem = [System.IO.Path]::GetFileNameWithoutExtension($name)
    $dir = $file.DirectoryName
    $parent = Split-Path $dir -Parent
    $leaf = Split-Path $dir -Leaf
    # a file's parent module is the module file beside it: `mod.rs` in its own directory, or the
    # directory's own name as a file one level up, or that crate root's lib.rs / main.rs.
    $candidates = @(
        (Join-Path $dir 'mod.rs'),
        (Join-Path $parent ($leaf + '.rs')),
        (Join-Path $dir 'lib.rs'),
        (Join-Path $dir 'main.rs')
    )
    foreach ($c in $candidates) {
        if (Test-Path $c) {
            $text = [regex]::Replace([System.IO.File]::ReadAllText($c), '(?s)(?<![A-Za-z0-9_])(?:b?r)(#*)".*?"\1', '""')
            if ($text -match ('(?m)^\s*(?:pub(?:\([a-z]+\))?\s+)?mod\s+' + [regex]::Escape($stem) + '\s*;')) { return $true }
        }
    }
    return $false
}

$files = Get-ChildItem (Join-Path $Root 'crates') -Recurse -Filter '*.rs'
$faults = 0
foreach ($f in $files) {
    $rel = $f.FullName.Substring($Root.Length).TrimStart('\')
    if (-not (Test-Declared $f $Root) -and ($undeclaredOk -notcontains $rel)) {
        $faults++
        Write-Host ("FAIL  " + $rel + "  nothing declares it, so rust never compiles it") -ForegroundColor Red
    }
    $rel = $f.FullName.Replace($Root, '')
    $r = Measure-Braces $f.FullName
    if ($r[0] -ne 0 -or $r[1] -ne '') {
        $faults++
        Write-Host ("FAIL  " + $rel + "  ends at " + $r[0] + "  closes early at " + $(if ($r[1]) { $r[1] } else { '-' })) -ForegroundColor Red
    }
    foreach ($line in (Find-StrayKeys $f.FullName)) {
        $faults++
        Write-Host ("FAIL  " + $rel + ":" + $line + "  a quoted key inside a call's arguments") -ForegroundColor Red
    }
}
Write-Host ("balance: " + $files.Count + " files, " + $faults + " faults")
exit $faults
