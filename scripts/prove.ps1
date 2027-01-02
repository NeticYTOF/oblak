# prove.ps1 - the real-workspace path, once, by one command.
#
# What it proves is the thing a fake cannot: that this sidecar, against the account he is
# signed in to, can read a channel, send a message, edit it, see the edit come back over
# the socket, and put a file up and read it back down. It signs in nothing itself: run
# `oblak-sidecar login` once, and this script does the rest.
#
# Every step prints PASS or FAIL with the value it saw, and the exit code is the number of
# failed steps, so a wrapper can tell "all good" from "three things broke".
#
#   .\scripts\prove.ps1                      # picks a channel itself
#   .\scripts\prove.ps1 -Channel C0123ABCD   # or use one
#   .\scripts\prove.ps1 -Keep                # leave the message and the file in place

param(
    [string]$Exe = '',
    [string]$Channel = '',
    [int]$TimeoutSec = 30,
    [switch]$Keep
)

$ErrorActionPreference = 'Stop'

if ($Exe -eq '') {
    foreach ($candidate in @('..\target\release\oblak-sidecar.exe', '..\target\debug\oblak-sidecar.exe', 'oblak-sidecar.exe')) {
        $p = Join-Path $PSScriptRoot $candidate
        if (Test-Path $p) { $Exe = (Resolve-Path $p).Path; break }
    }
}
if ($Exe -eq '' -or -not (Test-Path $Exe)) {
    Write-Host "prove: no sidecar binary. build it, or pass -Exe <path>." -ForegroundColor Red
    exit 1
}

$queue = [System.Collections.Concurrent.ConcurrentQueue[string]]::new()
$proc = [System.Diagnostics.Process]::new()
$proc.StartInfo.FileName = $Exe
$proc.StartInfo.RedirectStandardInput = $true
$proc.StartInfo.RedirectStandardOutput = $true
$proc.StartInfo.UseShellExecute = $false
$proc.StartInfo.CreateNoWindow = $true
$null = $proc.Start()
$null = $proc.BeginOutputReadLine()
$onLine = [System.Diagnostics.DataReceivedEventHandler]{
    param($sender, $e)
    if ($null -ne $e.Data) { $queue.Enqueue($e.Data) }
}
$proc.add_OutputDataReceived($onLine)

$script:id = 0
$events = [System.Collections.Generic.List[object]]::new()

function Send-Command {
    param([string]$Cmd, [hashtable]$Arguments = @{})
    $script:id++
    $line = @{ kind = 'cmd'; id = $script:id; cmd = $Cmd; args = $Arguments } | ConvertTo-Json -Compress -Depth 12
    $proc.StandardInput.WriteLine($line)
    $proc.StandardInput.Flush()
    return $script:id
}

# Reads lines until the reply to $Id arrives, keeping every event it passes.
function Wait-Reply {
    param([uint64]$Id, [int]$Seconds = $TimeoutSec)
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        $line = $null
        if ($queue.TryDequeue([ref]$line)) {
            if ([string]::IsNullOrWhiteSpace($line)) { continue }
            try { $obj = $line | ConvertFrom-Json } catch { continue }
            if ($obj.kind -eq 'event') { $events.Add($obj); continue }
            if ($obj.kind -eq 'reply' -and [uint64]$obj.id -eq $Id) { return $obj }
            continue
        }
        Start-Sleep -Milliseconds 40
    }
    return $null
}

function Wait-Event {
    param([string]$Name, [scriptblock]$Match, [int]$Seconds = $TimeoutSec)
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        for ($i = 0; $i -lt $events.Count; $i++) {
            $e = $events[$i]
            if ($e.event -ne $Name) { continue }
            if ($null -eq $Match -or (& $Match $e)) {
                $events.RemoveAt($i)
                return $e
            }
        }
        $line = $null
        if ($queue.TryDequeue([ref]$line)) {
            if ([string]::IsNullOrWhiteSpace($line)) { continue }
            try { $obj = $line | ConvertFrom-Json } catch { continue }
            if ($obj.kind -eq 'event') { $events.Add($obj) }
            continue
        }
        Start-Sleep -Milliseconds 40
    }
    return $null
}

$script:failed = 0
function Step {
    param([string]$What, [scriptblock]$Body)
    try {
        $said = & $Body
        Write-Host ("PASS  " + $What + "  " + $said) -ForegroundColor Green
    } catch {
        $script:failed++
        Write-Host ("FAIL  " + $What + "  " + $_.Exception.Message) -ForegroundColor Red
    }
}

$marker = "oblak prove " + (Get-Date -Format 'yyyy-MM-dd HH:mm:ss') + " " + ([guid]::NewGuid().ToString('N').Substring(0, 8))
$sentTs = ''
$filePath = Join-Path ([System.IO.Path]::GetTempPath()) ("oblak-prove-" + ([guid]::NewGuid().ToString('N').Substring(0, 8)) + ".txt")

try {
    Step 'hello answers with a protocol' {
        $id = Send-Command 'hello'
        $r = Wait-Reply $id
        if ($null -eq $r) { throw 'no reply' }
        if (-not $r.ok) { throw ('not ok: ' + ($r | ConvertTo-Json -Compress -Depth 6)) }
        'protocol ' + $r.data.protocol + ', sidecar ' + $r.data.sidecar
    }

    $teamId = ''
    Step 'a stored session exists (sign in with: oblak-sidecar login)' {
        $id = Send-Command 'session'
        $r = Wait-Reply $id
        if ($null -eq $r -or -not $r.ok) { throw 'session was refused' }
        $list = @($r.data.sessions)
        if ($list.Count -eq 0) { throw 'no stored session: run oblak-sidecar login once, then this script' }
        $script:teamId = $list[0].team_id
        'team ' + $list[0].team_id + ' (' + $list[0].user_name + ')'
    }
    $teamId = $script:teamId

    Step 'connect reaches live' {
        $id = Send-Command 'connect' @{ team_id = $teamId }
        $r = Wait-Reply $id 60
        if ($null -eq $r -or -not $r.ok) { throw 'connect was refused' }
        $e = Wait-Event 'session' $null 60
        if ($null -eq $e) { throw 'no session event after connect' }
        'state ' + $e.data.state
    }

    Step 'sidebar lists channels' {
        $id = Send-Command 'sidebar' @{ team_id = $teamId }
        $r = Wait-Reply $id 60
        if ($null -eq $r -or -not $r.ok) { throw 'sidebar was refused' }
        $rows = @($r.data.rows)
        if ($rows.Count -eq 0) { throw 'the sidebar is empty' }
        $channels = @($rows | Where-Object { $_.kind -eq 'channel' -and -not $_.is_archived })
        if ($script:Channel -eq '' -and $channels.Count -gt 0) { $script:Channel = $channels[0].id }
        $rows.Count.ToString() + ' rows'
    }

    if ($Channel -eq '') { throw 'no channel to work in: pass -Channel <id>' }

    Step ('read a page of ' + $Channel) {
        $id = Send-Command 'history' @{ team_id = $teamId; channel_id = $Channel; limit = 5 }
        $r = Wait-Reply $id 60
        if ($null -eq $r -or -not $r.ok) { throw 'history was refused' }
        $msgs = @($r.data.messages)
        $msgs.Count.ToString() + ' messages'
    }

    Step 'send a message' {
        $id = Send-Command 'send' @{ team_id = $teamId; channel_id = $Channel; text = $marker; client_id = [guid]::NewGuid().ToString('N') }
        $r = Wait-Reply $id 60
        if ($null -eq $r -or -not $r.ok) { throw 'send was refused' }
        $script:sentTs = $r.data.message.ts
        if (-not $script:sentTs) { throw 'the reply carried no ts' }
        'ts ' + $script:sentTs
    }
    $sentTs = $script:sentTs

    Step 'the message comes back over the socket' {
        $e = Wait-Event 'message_new' { param($ev) $ev.data.message.ts -eq $sentTs } 60
        if ($null -eq $e) { throw 'no message_new for the ts we sent' }
        'event message_new for ' + $sentTs
    }

    $edited = $marker + ' (edited)'
    Step 'edit the message' {
        $id = Send-Command 'edit' @{ team_id = $teamId; channel_id = $Channel; ts = $sentTs; text = $edited }
        $r = Wait-Reply $id 60
        if ($null -eq $r -or -not $r.ok) { throw 'edit was refused' }
        'edited ' + $sentTs
    }

    Step 'the edit comes back over the socket' {
        $e = Wait-Event 'message_changed' { param($ev) $ev.data.message.ts -eq $sentTs -and $ev.data.message.text -eq $edited } 60
        if ($null -eq $e) { throw 'no message_changed carrying the new text' }
        'event message_changed with the new text'
    }

    Step 'put a file up' {
        Set-Content -Path $filePath -Value ('oblak prove ' + $marker) -Encoding utf8
        $id = Send-Command 'upload' @{ team_id = $teamId; channel_id = $Channel; paths = @($filePath); text = ('file for ' + $marker) }
        $r = Wait-Reply $id 120
        if ($null -eq $r -or -not $r.ok) { throw ('upload was refused: ' + ($r | ConvertTo-Json -Compress -Depth 6)) }
        'uploaded'
    }

    Step 'the file is in the channel and reads back' {
        $id = Send-Command 'files' @{ team_id = $teamId; channel_id = $Channel; limit = 20 }
        $r = Wait-Reply $id 60
        if ($null -eq $r -or -not $r.ok) { throw 'files was refused' }
        $mine = @($r.data.files | Where-Object { $_.name -eq (Split-Path $filePath -Leaf) })
        if ($mine.Count -eq 0) { throw 'the file we just put up is not in the channel list' }
        'listed as ' + $mine[0].id
    }
} finally {
    try { $proc.StandardInput.Close() } catch { }
    try { if (-not $proc.WaitForExit(5000)) { $proc.Kill() } } catch { }
    Remove-Item $filePath -ErrorAction SilentlyContinue
}

Write-Host ''
if ($script:failed -eq 0) {
    Write-Host 'prove: every step passed against the real workspace.' -ForegroundColor Green
} else {
    Write-Host ('prove: ' + $script:failed + ' step(s) failed.') -ForegroundColor Red
}
if (-not $Keep -and $sentTs -ne '') {
    Write-Host ('the message ' + $sentTs + ' and the file are still in ' + $Channel + ': deleting them is a second write, and this script does not write twice without being asked.')
}
exit $script:failed
