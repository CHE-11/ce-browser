# Times one navigation on the running browser, or on servo-bench.
# WebView2 is the default app. CEF is the page-engine-cef feature build, started
# separately with CE_ENGINE_BENCH=1. Servo is engines/servo-bench and is not linked in.
param(
    [ValidateSet("webview2", "cef", "servo")]
    [string]$Engine = "webview2",
    [string]$Url = "https://example.com",
    [ValidateRange(1, 500)][int]$Tabs = 1,
    [ValidateRange(2, 10000)][int]$Switches = 100,
    [ValidateRange(0, 120)][int]$IdleSeconds = 0,
    [ValidateRange(0, 2147483647)][int]$TraceProcessId = 0,
    [ValidateRange(1, 120)][int]$SampleSeconds = 60
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$passage = Join-Path $root "scripts\passage.ps1"

function Read-TreeUsage([int]$Root) {
    $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, WorkingSetSize, UserModeTime, KernelModeTime, ReadTransferCount, WriteTransferCount, Name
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
    $ticks = @{}
    $transfers = @{}
    $webviews = 0
    foreach ($proc in $all) {
        if ($ids.Contains([int]$proc.ProcessId)) {
            $sum += [int64]$proc.WorkingSetSize
            if ($proc.Name -eq "msedgewebview2.exe") { $webviews++ }
            $transfers[[int]$proc.ProcessId] = @([int64]$proc.ReadTransferCount, [int64]$proc.WriteTransferCount)
            $ticks[[int]$proc.ProcessId] = [int64]$proc.UserModeTime + [int64]$proc.KernelModeTime
        }
    }
    if (!$ticks.ContainsKey($Root)) { throw "Browser process exited during measurement" }
    return @{ bytes = $sum; ticks = $ticks; transfers = $transfers; webviews = $webviews; at = [Diagnostics.Stopwatch]::GetTimestamp() }
}

# This path also works with a running optimized build. It opens no tabs,
# requires no Passage endpoint and emits only aggregate numeric samples.
if ($TraceProcessId) {
    $before = Read-TreeUsage $TraceProcessId
    $origin = $before.at
    $started = [Diagnostics.Stopwatch]::StartNew()
    while ($started.Elapsed.TotalSeconds -lt $SampleSeconds) {
        Start-Sleep -Milliseconds 1000
        $after = Read-TreeUsage $TraceProcessId
        $seconds = ($after.at - $before.at) / [Diagnostics.Stopwatch]::Frequency
        $cpu = $read = $written = [long]0
        foreach ($id in $after.ticks.Keys) {
            if (!$before.ticks.ContainsKey($id)) { continue }
            $cpu += $after.ticks[$id] - $before.ticks[$id]
            $read += $after.transfers[$id][0] - $before.transfers[$id][0]
            $written += $after.transfers[$id][1] - $before.transfers[$id][1]
        }
        $gpu = $null
        try {
            $engines = Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -Property Name, UtilizationPercentage
            foreach ($engine in $engines) {
                if ($engine.Name -match '^pid_(\d+)_' -and $after.ticks.ContainsKey([int]$Matches[1])) {
                    $gpu = [Math]::Max([double]$gpu, [double]$engine.UtilizationPercentage)
                }
            }
        } catch { $gpu = $null }
        [pscustomobject]@{
            # Timestamp the process sample itself. GPU queries can finish much later.
            intervalStartMs = [Math]::Round(($before.at - $origin) * 1000 / [Diagnostics.Stopwatch]::Frequency, 3)
            elapsedMs = [Math]::Round(($after.at - $origin) * 1000 / [Diagnostics.Stopwatch]::Frequency, 3)
            cpuOneCorePercent = [Math]::Round($cpu / 1e5 / $seconds, 2)
            busiestGpuEnginePercent = $gpu
            readBytes = $read
            writtenBytes = $written
            workingSetBytes = $after.bytes
            processes = $after.ticks.Count
            webview2Processes = $after.webviews
        } | ConvertTo-Json -Compress
        $before = $after
    }
    return
}

function Measure-IdleUsage([int]$Root, [string]$Phase) {
    if (!$IdleSeconds) { return }
    Start-Sleep -Seconds 3
    $beforeIdle = Read-TreeUsage $Root
    Start-Sleep -Seconds $IdleSeconds
    $afterIdle = Read-TreeUsage $Root
    $cpuTicks = [long]0
    $matched = 0
    foreach ($key in $beforeIdle.ticks.Keys) {
        if ($afterIdle.ticks.ContainsKey($key)) {
            $cpuTicks += $afterIdle.ticks[$key] - $beforeIdle.ticks[$key]
            $matched++
        }
    }
    $wall = ($afterIdle.at - $beforeIdle.at) / [Diagnostics.Stopwatch]::Frequency
    # Sum of surviving processes, with 100% representing one logical CPU.
    $cpu = [Math]::Round($cpuTicks / 1e5 / $wall, 2)
    Write-Output "engine-bench: event=idle phase=$Phase one_core_pct=$cpu bytes=$($afterIdle.bytes) matched=$matched processes=$($afterIdle.ticks.Count)"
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

$baseline = (Read-TreeUsage ([int]$health.pid)).bytes
Measure-IdleUsage ([int]$health.pid) "before"
Write-Output "engine-bench: event=memory-before engine=$Engine tabs=0 bytes=$baseline pid=$($health.pid)"
$before = Get-Date
$opened = New-Object System.Collections.Generic.List[int]
$initial = (& $passage tabs | ConvertFrom-Json).result
if (!$initial.tabs) { throw "Cannot identify existing tabs" }
$original = $initial.activeId
if ($Url -match '^ce://(bookmarks|newtab)') { throw "Use ce://history for independent internal tabs" }
try {
    for ($n = 1; $n -le $Tabs; $n++) {
        $background = $Tabs -gt 1
        $body = @{ command = "create_tab"; args = @{ url = $Url; background = $background } } | ConvertTo-Json -Compress
        $created = (& $passage invoke $body | ConvertFrom-Json).result
        if (!$created -or $created -in $initial.tabs.id -or $opened.Contains([int]$created)) {
            throw "Expected a new, independent benchmark tab"
        }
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
    if ($ready.Count -ne $opened.Count) { throw "Some benchmark tabs never loaded" }
    if ($opened.Count -ge 2) {
        # Warm both views first. Sample command round trips separately from paint.
        $samples = for ($i = 0; $i -lt ($Switches + 2); $i++) {
            $body = @{ command = "activate_tab"; args = @{ id = $opened[$i % 2] } } | ConvertTo-Json -Compress
            $watch = [Diagnostics.Stopwatch]::StartNew()
            $response = & $passage invoke $body | ConvertFrom-Json
            $watch.Stop()
            if ($response.error -or $response.ok -eq $false) { throw "Activation failed" }
            if ($i -ge 2) { $watch.Elapsed.TotalMilliseconds }
        }
        $sorted = @($samples | Sort-Object)
        $median = ($sorted[[math]::Floor(($Switches - 1)/2)] + $sorted[[math]::Floor($Switches/2)]) / 2
        $p95 = $sorted[[math]::Ceiling($Switches * 0.95) - 1]
        Write-Output "engine-bench: event=activation-roundtrip samples=$Switches median_ms=$median p95_ms=$p95"
    }
    $end = & $passage health | ConvertFrom-Json
    if ($end.startedAt -ne $health.startedAt) { throw "Browser restarted during benchmark" }
    $counts = [ordered]@{}
    foreach ($event in @("activation", "placement", "snapshot", "layout", "visible_write", "park_write", "remote_write")) {
        $counts[$event] = [long]$end.performance.$event.count - [long]$health.performance.$event.count
    }
    Write-Output "engine-bench: counts=$(ConvertTo-Json -InputObject $counts -Compress)"

    $memory = (Read-TreeUsage ([int]$health.pid)).bytes
    Write-Output "engine-bench: event=memory engine=$Engine tabs=$Tabs bytes=$memory pid=$($health.pid)"
    Measure-IdleUsage ([int]$health.pid) "loaded"

} finally {
    $current = & $passage health | ConvertFrom-Json
    if ($current.startedAt -ne $health.startedAt) { throw "Refusing to close tabs in a different process" }
    if ($original) {
        $body = @{ command = "activate_tab"; args = @{ id = $original } } | ConvertTo-Json -Compress
        & $passage invoke $body | Out-Null
    }
    foreach ($id in $opened) {
        $body = @{ command = "close_tab"; args = @{ id = $id } } | ConvertTo-Json -Compress
        & $passage invoke $body | Out-Null
    }
}
Measure-IdleUsage ([int]$health.pid) "closed"
