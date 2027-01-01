# balance.ps1 - three faults a compiler would catch, caught without one.
#
#   1. braces that do not balance. A merge that loses one produces a file that cannot parse.
#   2. a quoted key inside a call's argument list - `"kind": "users",` between a command name and
#      its json. Six of those were in main.rs and each was a syntax error.
#   3. a struct field initialised outside its literal: ten of App's were above `Self {` instead of
#      inside it, which does not parse either. Declared fields are counted against the fields of
#      the `Self { ... }` literal in the same impl, in both directions.
#
# None of this is a parser. Strings, raw strings, char literals, lifetimes and comments are
# skipped so their brackets and quotes do not count. Indentation is never assumed: a matcher that
# wanted twelve spaces could not see a block indented with tabs, which is how fault 3 hid.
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

function Measure-Braces($lines) {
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

function Find-StrayKeys($lines) {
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

function Find-FieldFaults($lines) {
    $faults = @()
    # every struct and its declared fields
    $structs = @{}
    $cur = $null
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i] -match '^\s*(?:pub\s+)?struct ([A-Za-z_0-9]+) \{') { $cur = $Matches[1]; $structs[$cur] = @{}; continue }
        if ($null -ne $cur) {
            if ($lines[$i] -match '^\s*\}') { $cur = $null; continue }
            if ($lines[$i] -match '^\s+(?:pub\s+)?([a-z_0-9]+):') { $structs[$cur][$Matches[1]] = $i + 1 }
        }
    }
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i] -notmatch 'Self \{') { continue }
        # the impl this literal sits in: `impl X for Y` is Y's, `impl X` is X's
        $owner = $null
        for ($j = $i; $j -ge 0; $j--) {
            if ($lines[$j] -match '^impl(?:<[^>]*>)?[^{]*\bfor\s+([A-Za-z_0-9]+)') { $owner = $Matches[1]; break }
            if ($lines[$j] -match '^impl(?:<[^>]*>)?\s+([A-Za-z_0-9]+)') { $owner = $Matches[1]; break }
        }
        if ($null -eq $owner -or -not $structs.ContainsKey($owner)) { continue }
        $inits = @{}
        $spread = $false
        $depth = 0
        for ($k = $i; $k -lt [Math]::Min($i + 400, $lines.Count); $k++) {
            if ($k -gt $i) {
                if ($lines[$k] -match '^\s+(?:pub\s+)?([a-z_0-9]+):') { $inits[$Matches[1]] = $k + 1 }
                if ($lines[$k] -match '\.\.') { $spread = $true }
            }
            $depth += ([regex]::Matches($lines[$k], '\{')).Count - ([regex]::Matches($lines[$k], '\}')).Count
            if ($depth -le 0) { break }
        }
        if (-not $spread) {
            foreach ($f in $structs[$owner].Keys) {
                if (-not $inits.ContainsKey($f)) { $faults += ($i + 1).ToString() + ': ' + $owner + '.' + $f + ' is declared at line ' + $structs[$owner][$f] + ' and not in the Self literal' }
            }
        }
        foreach ($f in $inits.Keys) {
            if (-not $structs[$owner].ContainsKey($f)) { $faults += $inits[$f].ToString() + ': ' + $owner + '.' + $f + ' is initialised and not declared' }
        }
    }
    return $faults
}

$files = Get-ChildItem (Join-Path $Root 'crates') -Recurse -Filter '*.rs'
$count = 0
foreach ($f in $files) {
    $rel = $f.FullName.Replace($Root, '')
    $lines = (Strip-Raw ([System.IO.File]::ReadAllText($f.FullName))) -split "`r?`n"
    $r = Measure-Braces $lines
    if ($r[0] -ne 0 -or $r[1] -ne '') {
        $count++
        Write-Host ("FAIL  " + $rel + "  ends at " + $r[0] + "  closes early at " + $(if ($r[1]) { $r[1] } else { '-' })) -ForegroundColor Red
    }
    foreach ($line in (Find-StrayKeys $lines)) {
        $count++
        Write-Host ("FAIL  " + $rel + ":" + $line + "  a quoted key inside a call's arguments") -ForegroundColor Red
    }
    foreach ($said in (Find-FieldFaults $lines)) {
        $count++
        Write-Host ("FAIL  " + $rel + ":" + $said) -ForegroundColor Red
    }
}
Write-Host ("balance: " + $files.Count + " files, " + $count + " faults")
exit $count
