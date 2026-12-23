# Native performance benchmarks

## Idle host and WebView2 usage

After restoration and builds finish, leave the development window undisturbed
and run `node scripts/idle-tree.mjs` from the repository root. The script takes
25 samples five seconds apart through Passage on port 1424. The debug-only
`tree_usage` tool samples the native host and its WebView2 descendants on demand.
It returns aggregate counters and a membership fingerprint based on process
IDs, creation times and assigned roles. Ordinary health checks do no extra
process enumeration. A role change excludes the interval just like a restart.

The sampler verifies that cumulative role CPU ticks sum to the reported
tree CPU time before calculating each role's mean over the same intervals.
WebView2 reports browser, GPU, utility and renderer process kinds. For
renderers, the sampler uses `extensionRenderer` when all observed frames
belong to extensions, `mixedRenderer` for mixed frames and
`unassignedRenderer` when it finds no frame sources. A process missing from the WebView2 snapshot is
`unknown`. The report contains no frame URLs or extension identifiers.
Workers without frames and injected scripts cannot be isolated this way.
GPU-process CPU measures processor time spent by that process. Hardware
GPU utilization requires separate GPU counters.

CPU is expressed as a percentage of one logical core. The mean weights
intervals by duration. Median, nearest-rank p95 and maximum describe individual
intervals. An incomplete sample fails the run. A membership change excludes
the affected interval from CPU statistics. Repeat a run with exclusions to
obtain uninterrupted coverage. Processes that start and exit between samples
can escape observation. Summed working sets can count shared pages repeatedly.
Keep these idle results separate from startup traces and host-only CPU.

Run Dev 173 recorded 120.60 seconds across 24 valid intervals, with ten
WebView2 descendants and zero exclusions. Host plus WebView2 CPU averaged
38.47% of one logical core (37.37% median, 47.61% p95, 48.90% maximum).
Summed working sets ranged from 940.58 to 945.32 MiB. This existing
development session had uncontrolled page and extension activity. The
sample cannot attribute CPU to a specific page, worker or graphics process
or establish a production startup bottleneck.

After the role counters were added, a separate Run Dev 173 capture covered
120.63 seconds with ten WebView2 descendants and all 24 intervals accepted.
The tree averaged 37.43% of one core (36.06% median, 48.21% p95, 50.03%
maximum). Summed working sets ranged from 945.38 to 950.86 MiB.

| Role | Mean CPU as percent of one logical core |
|---|---:|
| GPU process | 22.95 |
| Renderers | 11.42 |
| Native host | 2.19 |
| Browser | 0.75 |
| Utility | 0.12 |
| Unknown | 0.00 |

No separate extension renderer was identified. GPU-process and renderer CPU
accounted for about 92% of this sample. The earlier aggregate capture has
no role breakdown. Treat these as two observations of a development session.
For attribution, compare a static local page against the same page with
continuous painting in an isolated profile and collect GPU engine utilization
alongside CPU and frame delays.

## Playback protection

With the native development app running on the default Passage port (1424),
run `node scripts/check-media-sleep.mjs` from the repository root. It extracts
the playback predicate from `src-tauri/src/tab_sleep.rs` and runs it in the UI
webview against a muted canvas stream in a temporary, same-origin frame.
The video clock must advance on play and resume. The predicate must detect
playback both directly and from the parent frame and report idle before play,
after pause and after removal. The fixture stops its tracks and removes the frame.

This checks the JavaScript predicate only. A separate background-tab test
must cover the native sweep, controller suspension and cross-origin players.

## Benchmark setup

Run these PowerShell commands from the repository root on Windows after **Run Dev** reports `passage: listening`. Leave the native window visible, finish any builds first and run one workload at a time. Use the same display, power mode and build for comparisons.

## Isolated guest

```powershell
./scripts/startup-bench.ps1 -Runs 10 -Tabs 0,5,25,50,100
./scripts/startup-bench.ps1 -Runs 1 -Tabs 5 -Exercise -Cycles 20
./scripts/startup-bench.ps1 -Runs 1 -Tabs 5 -Exercise -Inputs 100 -ObservePixels
```

The [startup script](startup-bench.ps1) launches debug guests one at a time with a temporary profile under `src-tauri/target/debug`. The debug workload uses the standard tab strip in an ephemeral profile. It does not test the minimal Guest shell. Port 1437 must be free. Use `-Port` for another guest port. Let the script close each guest. A changed dev process, a different guest PID or an unclosed guest stops the batch. Check the reported PID before closing a leftover window.

Each launch prints JSON. `readyMs` starts before launching the process and ends when polling observes a positioned page, the expected tab count, a selection and first contentful paint. It includes observation overhead. `pageFcpMs` uses the page's navigation clock. Native milestones use the Rust process clock. Avoid subtracting measurements from different clocks.

Zero tabs opens the default page. Positive counts use in-memory History entries with the last one selected. This exercises restoration and lazy page creation. It excludes reading a real session file, profile sync, extensions and normal Windows registration. These are fresh processes with potentially warm disk caches.

[Guest checks](../frontend/scripts/guest-checks.mjs) exercise workspaces, split views, sleep, window controls and popups. Layout previews send temporary settings events to the guest UI. `-Cycles` repeats creation, navigation, switching and closure. `-Inputs` alternates two loaded History tabs using Passage clicks and Enter presses and records selection and focus. With at least four inputs both input types run.

Optional `-ObservePixels` compiles the [Windows probe](guest-pixel.cs) with PowerShell Add-Type. Keep the guest unobscured and in front. The probe checks ownership and samples the centre point of the guest while test pages alternate red and blue. The reported interval runs from the webview's input event to detection of the incoming color. It includes polling and clock resolution error. `other_samples` counts readings classified as neither color. A zero count cannot rule out short flashes or gaps elsewhere on the screen. No screenshots are saved.

## Running dev profile

These commands create and close temporary History tabs in the running profile. Use a test profile with a single selected tab. Avoid interacting with the browser until cleanup finishes. Recent tabs and session metadata can change.

```powershell
./scripts/tab-switch-bench.ps1
./scripts/engine-bench.ps1 -Url ce://history -Tabs 5 -Switches 100 -IdleSeconds 5
```

[Tab switching](tab-switch-bench.ps1) times synthetic DOM input to React selection. [Engine measurements](engine-bench.ps1) include PowerShell, Passage and command completion. They also report native counts, summed working sets and CPU use for surviving process IDs. One fully occupied logical core is 100%. Shared memory can be counted multiple times.

## Windows measurements, December 17, 2026

Each batch below contains ten successful debug launches per row. Both batches already included startup and session optimizations. They illustrate run-to-run variability. There was no equivalent pre-change matrix, so the 30% and 40% startup goals remain unverified.

| Restored tabs | First batch median ready (ms) | Repeat median ready (ms) | Repeat maximum ready (ms) | Repeat median UI commits | Repeat median tab snapshots |
| --- | ---: | ---: | ---: | ---: | ---: |
| Fresh | 5,575 | 3,726.5 | 4,406 | 35.5 | 31 |
| 5 | 5,038.5 | 3,567 | 3,833 | 35 | 43 |
| 25 | 6,140.5 | 3,745.5 | 4,363 | 37 | 40.5 |
| 50 | 4,940 | 2,849.5 | 3,030 | 32 | 33 |
| 100 | 5,107.5 | 3,002 | 3,127 | 28 | 32 |

Concurrent Guest work rebuilt the shared dev app after the 25-tab repeat. One partial 50-tab batch and one retry during a missing frontend import were excluded. The 50- and 100-tab repeats ran in fresh batches after the rebuild. At observed readiness the 100-tab runs had created at most three page views. The entry-size and release measurements below preceded those concurrent changes.

| Measurement | Earlier | Later |
| --- | ---: | ---: |
| Production entry JavaScript including module preloads, raw bytes | 2,329,888 | 690,022 |
| Five History tabs, 100 activation round trips, median / p95 | 355 / 563 ms | 240 / 569 ms |
| Synthetic mouse to selection, median / p95 | 62.45 / 128.6 ms | 31.9 / 59.4 ms |
| Synthetic keyboard to selection, median / p95 | 62.5 / 252.8 ms | 32.8 / 104.1 ms |

The final synthetic sample added 315 IPC calls and 320 commits without additional recorded long tasks or layout shifts. Command latency varied significantly, including a separate run at 92 / 210 ms. The final process-tree samples before, loaded and after cleanup were 2.09, 3.60 and 2.17 GB across 19, 24 and 19 processes. CPU was 86%, 108% and 80% of one logical core over five-second intervals. These short observations cannot establish long-term resource stability.

Two guest runs each focused the requested page on all 100 inputs. Neither sampled an intermediate color. The repeat reached exactly 50 ms p95, so the strict target of less than 50 ms was not consistently met. Website rendering, heavy profiles and monitors at different scales need separate tests.

| Guest workload | Selection median / p95 | Visible color change median / p95 |
| --- | ---: | ---: |
| Before concurrent Guest changes | 19.15 / 29.9 ms | 27 / 39 ms |
| After shared dev rebuild | 27.4 / 50 ms | 28 / 50 ms |

The second guest also completed 20 create, navigate, activate and close cycles. The test confirmed each closed webview disappeared. History and Reading popups took 138 and 240 ms to open, and History reopened in 71 ms. These are single samples including polling. A prior reopen timed out, so the script now waits for each popup to close before proceeding.

The optimized unsigned release guest had a responsive window at 1,320 ms and exited cleanly. This is one window observation. Passage is disabled in release builds. Ordinary launches can run Windows file-handler registration even with a temporary profile. The synthetic debug workload skips it.

## Initial website loading and large libraries

### Reproducible local checks

Run `node frontend/scripts/test-browser-performance.mjs` for correctness and
`node frontend/scripts/bench-bookmarks.mjs` for the in-memory comparison.
Both use project dependencies. The latter measures a fresh omnibox source
against an already indexed source, with a new tab array each time. The
fixture holds history empty and uses generated example.org links. It
discards three warm-up samples and reports 100 observations in milliseconds.

For the rendered check, pass the contents of
[bookmark-window-fixture.js](../frontend/scripts/bookmark-window-fixture.js)
as the expression to Passage `eval` on `ui` with a 20 second timeout. Keep
the dev window visible. This mounts an offscreen React root using the real
BookmarkWindow component, selects synthetic rows, changes folders, updates
one row and removes another. It unmounts in a finally block. It does not
invoke bookmark edits, load remote icons or change the user's library.

The debug guest driver accepts `-Pinned -Tabs 5,10,15 -Runs 10`.
Keep these results separate from website loading. Guests use internal History
pages and exclude regular profile, sync and extension startup.

### Measurements on December 23, 2026

One Windows Node run, in milliseconds. Each cell contains median / p95 / worst.
These are JavaScript costs. They exclude IPC, DOM rendering, remote navigation
and WebView2 startup.

| Links | Pins | Fresh omnibox index | Reuse with fresh tab array | Indexed search |
| ---: | ---: | --- | --- | --- |
| 0 | 5 | 0.009 / 0.022 / 0.059 | 0.007 / 0.012 / 0.024 | <0.001 / 0.001 / 0.040 |
| 10,000 | 5 | 8.219 / 17.612 / 28.091 | 0.014 / 0.017 / 0.058 | 0.728 / 0.754 / 0.768 |
| 50,000 | 5 | 51.616 / 70.206 / 81.624 | 0.143 / 0.206 / 0.419 | 4.016 / 4.772 / 19.800 |
| 50,000 | 15 | 60.278 / 78.627 / 89.381 | 0.128 / 0.154 / 0.267 | 3.733 / 4.440 / 19.974 |

A separate before/after probe used the same generated links, five tabs,
three warm-ups and 20 measured iterations. The lower middle sample was
9.150 ms before and 0.053 ms after at 10k, and 47.942 ms before and
0.273 ms after at 50k. The 100-sample table is the repeatable comparison
within the current version. Initial indexing still costs time, especially
if the first query arrives before idle preparation completes.

In a 550 by 360 native dev fixture with variable heights, the midpoint
mounted 28 rows for 10k column entries and 26 list rows, 22 search rows and
44 cards and 28 headline rows for 50k entries. All five modes reached
the final item, selected the expected index after scrolling and rendered
the edited last item after deletion. In a separate 100-frame idle check,
the dev UI had a 16.7 ms median frame interval, 16.9 ms p95, 17.1 ms worst
and no long tasks. Idle frame intervals do not measure input latency.
A separate two-folder check restored 217,000 and 8,500 pixel offsets.
This verifies viewport scaling. Real folder interactions, favicon traffic
and input-to-paint latency still need end-to-end measurements.

### Additional Windows fixture results

The expanded native fixture uses a 120-pixel scroll increment on each of
100 animation frames. One dev run of the 50,000-link list recorded
16.7 ms median, 16.8 ms p95 and 16.9 ms maximum frame interval. It also
checked that the mounted rows advanced and the folder offset survived
a round trip. The list reached the second animation frame after its rows
appeared in 20.4 ms. The equivalent samples were 21.5 ms for columns,
61.1 ms for search, 25.0 ms for cards and 26.6 ms for headlines. These
single mount samples exclude imports, data generation, indexing, file I/O
and webview creation. They cannot establish the full manager's cold-open
latency or the value of prewarming.

The Rust test fixtures under `src-tauri/target/test-fixtures` use fresh
directories for every run. In one debug run, 200 unchanged identity checks
across two profiles took 22.58 ms total. Four same-size atomic writes and
replacement checks in the inactive profile took 46.52 ms total. The Windows
notification arrived before the fallback poll. A separate test reopened
10,000 saved links, renamed and moved a link, removed a second link and
verified the complete tree after another save and reload. These tests use
the local filesystem. Cloud transfer and cross-device conflict timing
remain unmeasured.

### Bookmark selection and drag regression

Pass [bookmark-input-fixture.js](../frontend/scripts/bookmark-input-fixture.js)
to Passage eval in the native dev UI with a 20 second timeout. This mounts
the manager content with 50,000 in-memory links and captures move requests
instead of writing them. Synthetic Shift and Ctrl clicks and Escape verify
selection. The fixture drags the third row, scrolls until its DOM node has
unmounted, then drops before the last link. It requires exactly one move
to index 49,999 and verifies the next click after both drop and cancellation.
It does not measure physical mouse input or cross-device synchronization.

In a Windows Node comparison, filtering the last 100 selected links for
selected ancestors took 80.356 ms median with the recursive bookmarkRootsOf
helper and 0.011 ms with the manager's indexed roots method. Both returned
the same ordered IDs. This used one flat 50,000-link bar, an empty Other
folder, three warm-ups and 20 measured calls per method. The comparison
excludes index construction, drag events, rendering and persistence.

### Native UI polling and tab-row checks

In Run Dev 70, compare two Passage `status` responses with the same
`startedAt`. For each native operation subtract the earlier `count` and
`total_us`. For host CPU as a percent of one logical core calculate
`100 * delta(nativeCpuUs) / delta(uptimeUs)`. This covers the browser host
only. For the UI, subtract two samples of `performance.now()` and
`window.cePerformance` in the same visible document. Use the IPC cursor to
identify command names. These sample windows have independent start and
end times. Reloading the UI resets its counters.

| Visible dev UI | Elapsed | Calls | React commits | Long tasks |
| --- | ---: | ---: | ---: | ---: |
| Before the polling changes | 72.97 s | 109 | 109 | 0 |
| After the polling changes | 73.82 s | 74 | 74 | 0 |

IPC fell from 1.49 to 1.00 calls/s in this idle sample. The first IPC log
included both `list_media` and `network_speed`. Only `network_speed` appeared
in the second log. Media scans still run when any window has an eligible
loaded website. The new status sampler caches aggregate memory for five
seconds and tries at most one additional renderer query after visible
pages return no frames. Per-tab memory and playback controls remain live.
In the post-change native sample, host CPU was 1.59% over 84.31 seconds.
The 83 status ticks took 1.46 seconds of combined elapsed time, including
waits. The baseline has no host CPU counter. These observations do not
establish a production CPU reduction.

A second visible, idle observation recorded 130 calls, 130 commits and
zero long tasks over 129.44 seconds in the UI. The host used 1.61% of
one core over 129.35 seconds. Passage recorded 126 status ticks (2,328 ms
combined), 126 frame synchronizations (3.3 ms) and 25 tray refreshes
(3.8 ms). The 21 aggregate memory reads (324 ms) and 63 tab samples
(54.6 ms) are included in the status ticks. The native sample also
recorded 129 network samples (731 ms). These totals include time waiting
for operations to finish and must not be added to CPU time.

Pass [tab-render-fixture.js](../frontend/scripts/tab-render-fixture.js) to
Passage `eval` on a visible `ui` with a 20-second timeout. The fixture mounts
the React tab rows in an inert container. Each step alternates the width
between 360 and 1,200 pixels, changes selection and updates a background
title. It checks the selected row, background label, split markers and
focus. It creates no native tabs and sends no activation commands.

| Synthetic pins | Updates | Median | p95 | Worst |
| ---: | ---: | ---: | ---: | ---: |
| 5 | 100 | 2.3 ms | 3.1 ms | 3.7 ms |
| 10 | 100 | 2.4 ms | 3.3 ms | 3.9 ms |
| 15 | 100 | 2.4 ms | 3.3 ms | 4.0 ms |

All rows stayed current and focus was stable in all three runs. The
measurement ends at the React layout effect. Native tab switching, real
input, compositor presentation and website rendering require separate tests.

### Opt-in native tracing

Launch an authorized test instance with `--ce-startup-trace`. Keep it open
for more than 60 seconds after the main window is constructed. The process
records a maximum of 8,192 triples in `startup-trace.json` under the app's
local data root. A new trace replaces the prior trace. Each triple contains
elapsed microseconds since launch, a fixed metric name and a number.
No page text, URLs, bookmark titles or extension identifiers are recorded.
Passage remains debug-only. Traces are disabled by default.

- Startup spans, navigation, controller calls, bookmark processing, sync
  scans and session work use microseconds. A mark has a zero value.
- `ui_queue` measures time waiting for the native UI thread. Only one probe
  can be outstanding. A blocked thread therefore creates a gap.
- `ui_commits_delta`, `ui_ipc_delta`, `long_tasks_delta`, `blocked_delta_us`
  and `bookmarks_ipc_delta_us` are interval increments across reporting
  webviews. Sum each key once per trace. Empty intervals are omitted. Older
  cumulative samples cannot be summed across webviews. The counters cover
  delivered intervals only. An early close or the trace deadline can lose
  a partial interval. Optimized commits cover browser and bookmark component
  boundaries. Dev Profiler commits include child updates.
  `input_delay_us` is the maximum observed event delay in a reporting interval.
  Short input events may fall below the observer threshold.
- `native_cpu_us` is cumulative kernel plus user CPU time for the native host.
  `switch_warm` times activation of an already painted tab in the native
  handler. A composited switch may take longer. `bookmarks_requested` marks
  an explicit reveal, `bookmarks_build` marks the manager webview setup and
  `bookmarks_ready` follows two animation frames after data becomes available.
  Test one opening in one window per trace to avoid ambiguous pairings.
- The browser UI reports `frame_us` and `pointer_delay_us` at most every
  100 ms and `input_sample_us` for trusted pointer-down, keyboard and wheel
  events. Each series is capped at 32 entries per reporting interval.
  Input delay ends at event dispatch in the browser UI. It excludes website
  input and cannot measure system cursor motion. Samples carry no coordinates
  or key values. Their timestamps are reconstructed from age at dispatch,
  so IPC latency limits the precision of overlap estimates.
- Compare `sync_cached` with `sync_read` while unchanged documents remain
  idle, after a same-size replacement and after an integrity audit. Lock a
  test document briefly, release it and confirm retry preserves the old values.
  Discovery of new files is limited to five-second polls. A provider preserving
  file identity and timestamps can require a minute for an integrity check.

For a separately authorized process run, the resource-only option of
[engine-bench.ps1](engine-bench.ps1) takes `-TraceProcessId` and
`-SampleSeconds 60`. Supply the test process ID at startup. It emits numeric
JSON samples without opening tabs or using Passage. CPU uses one logical core
as 100 percent. Read and write counters include non-disk I/O. CPU and I/O
deltas cover processes surviving both samples. Summed working sets can count
shared pages more than once. GPU reports the busiest observed process engine.
A null value indicates missing counters. Use platform tracing on the test
machine to distinguish physical disk stalls and software rendering.
A slow frame can have several causes and does not establish GPU saturation.

### Offline trace report

Run `node --test scripts/startup-report.test.mjs frontend/scripts/test-browser-performance.mjs`
for synthetic coverage. To summarize measured traces, pipe a JSON array of
runs into `node scripts/startup-report.mjs`. An example using an isolated
project-local capture follows.

```powershell
$run = @{
    workload = "combined"
    build = "dev"
    phase = "after"
    cache = "cold"
    pages = "local"
    trace = Get-Content -LiteralPath .\captures\startup-trace.json -Raw | ConvertFrom-Json
}
ConvertTo-Json -InputObject @($run) -Depth 8 -Compress | node scripts/startup-report.mjs
```

Use one object per process launch. Workload labels in matrix order are
`empty`, `pins`, `library`, `combined`, `extensions`, `sync`, `full` and
`stress`. Use `dev` or `optimized`, `before` or `after`, `cold` or `warm`,
and `local`, `web` or `bookmarks` for the remaining labels. The report keeps
each combination separate. Match the synthetic profile, hardware and build
options before comparing rows. Each run contributes one value for each
available launch metric. Latency distributions pool individual timed events.
The report uses nearest-rank p95 and reports missing evidence as null.

The optional `samples` array accepts the numeric JSON rows from the
`-TraceProcessId` sampler. Set `resourceOffsetMs` to the measured time from
the trace origin to the sampler's first baseline read. Omit the offset
when unknown. Only aligned runs contribute resource intervals overlapping
pointer delays of at least 50 ms. The report counts each delay at most once
per native operation. Different operations can overlap the same delay.
Treat overlaps as leads for controlled comparisons. Check `short`, `capped`,
missing sample counts and `alignedRuns` before drawing conclusions.

### Production comparison still required

Use equivalent isolated synthetic profiles in debug and optimized builds.
Keep Windows, WebView2, hardware acceleration, power plan, foreground window
size and scale fixed. Compare trace-enabled and trace-disabled runs to
estimate measurement overhead. Never use a personal sync root as a fixture.

| Workload | Bookmarks | Pins | Extensions | Shared root |
| --- | ---: | ---: | --- | --- |
| Empty | 0 | 0 | Off | Off |
| Pins | 0 | 5 | Off | Off |
| Library | 10,000 | 0 | Off | Off |
| Combined | 10,000 | 5 | Off | Off |
| Extension comparison | 10,000 | 5 | On | Off |
| Sync comparison | 10,000 | 5 | Off | On |
| Full | 10,000 | 5 | On | On |
| Stress | 50,000 | 15 | On | On |

Run ten cold-process launches per row. Keep warm process/cache results
separate. Repeat local pages and permitted real websites separately.
Collect at least 100 switches and 100 input samples per comparison. Record
time to first usable page, time to last ready pin, p50, p95 and maximum
input and frame delay, CPU, working set, I/O, GPU and WebView2 counts.
Correlate long frames and pointer stalls with controller creation, sync
reads and worker startup. Vary one extension at a time to attribute costs.
Verify visible split partners, focus, promoted and closed tabs, crash recovery,
download and media continuity, password managers and notification delivery.

Keep the existing loaded-page target below 50 ms p95. Treat additional
targets as provisional until representative optimized samples are available.
Use fewer than 100 mounted rows for this fixture, p95 below 5 ms for repeated
50k omnibox preparation, and zero duplicate page creations per tab. Check
for zero full reads of clean documents between integrity checks. Report
misses and compare launch and sustained idle figures against matching
baselines. No production or competing-browser speed claim follows from the
microbenchmarks alone.

### Compare matched captures

Use the same array of labelled runs as the offline report. For example,
with the array in `$runs`, run the following command.

```powershell
ConvertTo-Json -InputObject @($runs) -Depth 8 -Compress | node scripts/startup-report.mjs --compare
```

Each suite lists all eight workloads. A `revision` suite compares before
and after with the build fixed. A `build` suite compares dev and optimized
with the revision fixed. The report never combines different cache states,
page sources or workloads. Use one machine, power plan, WebView2 version,
extension inventory and fixture version per input array. The labels alone
cannot verify that those conditions match.

Inspect `gaps` first. A comparison requires equal launch counts, at least
ten launches on each side, no short or capped traces, and at least 100
warm activations and 100 UI input samples per side. The same minimum is
used for warm-cache suites. Rows without enough evidence list the gaps
instead of producing a delta. The regular report still shows the individual
measurements, including startup-only runs.

For each available median, p95 and worst value, `delta` is the candidate
minus the baseline in the original report units. Negative latency deltas
mean shorter times. A zero baseline gives a null percentage. Missing
metrics stay null. Compare event counts alongside the percentiles, since
different runs can contribute different numbers of observations. The
50 ms flag covers the native warm activation handler only. Verify the
visible result separately before attributing a change to page rendering.
