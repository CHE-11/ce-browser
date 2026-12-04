# Times one navigation on the running browser, or on servo-bench.
# WebView2 is the default app. CEF is the page-engine-cef feature build, started
# separately with CE_ENGINE_BENCH=1. Servo is engines/servo-bench and is not linked in.
param(
    [ValidateSet("webview2", "cef", "servo")]
    [string]$Engine = "webview2",
    [string]$Url = "https://example.com",
    [int]$Tabs = 1
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$passage = Join-Path $root "scripts\passage.ps1"

function Read-TreeMemory([int]$Root) {
    $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, WorkingSetSize
    $ids = [System.Collections.Generic.HashSet[int]]::new()
    [void]$ids.Add($Root)
    $changed = $true
    while ($changed) {
        $changed = $false
        foreach ($proc in $all) {
            $procId = [int]$proc.ProcessId
            $parent = [int]$proc.ParentProcessId
            if ($ids.Contains($parent) -and -not $ids.Contains($procId)) {
                [void]$ids.Add($procId)
                $changed = $true
            }
        }
    }
    $sum = [int64]0
    foreach ($proc in $all) {
        if ($ids.Contains([int]$proc.ProcessId)) {
            $sum += [int64]$proc.WorkingSetSize
        }
    }
    return $sum
}

if ($Engine -eq "servo") {
    $manifest = Join-Path $root "engines\servo-bench\Cargo.toml"
    $started = Get-Date
    & cargo run --quiet --manifest-path $manifest -- $Url
    $elapsed = [int]((Get-Date) - $started).TotalMilliseconds
    Write-Output "engine-bench: event=process engine=servo url=$Url wall_ms=$elapsed"
    exit $LASTEXITCODE
}

$health = & $passage health | ConvertFrom-Json
if (-not $health.startedAt) {
    throw "The browser is not running. Start it, then run this script again."
}

$baseline = Read-TreeMemory ([int]$health.pid)
Write-Output "engine-bench: event=memory-before engine=$Engine tabs=0 bytes=$baseline pid=$($health.pid)"
$before = Get-Date
$opened = New-Object System.Collections.Generic.List[int]
for ($n = 1; $n -le $Tabs; $n++) {
    $background = $Tabs -gt 1
    $body = @{ command = "create_tab"; args = @{ url = $Url; background = $background } } | ConvertTo-Json -Compress
    $created = (& $passage invoke $body | ConvertFrom-Json).result
    $opened.Add([int]$created)
    Write-Output "engine-bench: event=tab-open engine=$Engine url=$Url tab=$created"
}

$deadline = (Get-Date).AddSeconds($(if ($Tabs -gt 1) { 90 } else { 45 }))
$finished = $false
do {
    Start-Sleep -Milliseconds 250
    $snap = (& $passage tabs | ConvertFrom-Json).result
    $ready = @($snap.tabs | Where-Object { $opened.Contains([int]$_.id) -and $_.url -like "$Url*" -and -not $_.loading })
    if (-not $finished -and $ready.Count -ge 1) {
        $ms = [int]((Get-Date) - $before).TotalMilliseconds
        Write-Output "engine-bench: event=nav-finished engine=$Engine url=$($ready[0].url) since_start_ms=$ms"
        $finished = $true
    }
    if ($ready.Count -ge $opened.Count) {
        break
    }
} while ((Get-Date) -lt $deadline)

if (-not $finished) {
    $ms = [int]((Get-Date) - $before).TotalMilliseconds
    Write-Output "engine-bench: event=nav-timeout engine=$Engine url=$Url since_start_ms=$ms"
}
if ($opened.Count -ge 2) {
    $switchStarted = Get-Date
    foreach ($id in @($opened[1], $opened[0])) {
        $body = @{ command = "activate_tab"; args = @{ id = $id } } | ConvertTo-Json -Compress
        & $passage invoke $body | Out-Null
    }
    $switchMs = [int]((Get-Date) - $switchStarted).TotalMilliseconds
    Write-Output "engine-bench: event=tab-switch engine=$Engine tabs=2 since_start_ms=$switchMs"
}

$memory = Read-TreeMemory ([int]$health.pid)
Write-Output "engine-bench: event=memory engine=$Engine tabs=$Tabs bytes=$memory pid=$($health.pid)"

foreach ($id in $opened) {
    $body = @{ command = "close_tab"; args = @{ id = $id } } | ConvertTo-Json -Compress
    & $passage invoke $body | Out-Null
}
