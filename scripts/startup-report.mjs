// Read an array of explicitly labelled runs from stdin. No file or profile discovery.
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

const workloads = ["empty", "pins", "library", "combined", "extensions", "sync", "full", "stress"];
const spans = ["create_view", "navigation", "extension_workers", "extension_sync", "sync_scan",
  "session_save", "status_tick", "media_scan", "network_sample", "bookmark_parse",
  "bookmark_clone", "bookmark_serialize", "placement", "focus"];
const durations = [...spans, "ui_queue", "frame_us", "input_sample_us", "pointer_delay_us",
  "switch_warm", "switch_sleeping", "switch_new", "switch_restored"];
const resources = ["cpuOneCorePercent", "busiestGpuEnginePercent", "readBytes", "writtenBytes",
  "workingSetBytes", "processes", "webview2Processes"];
const valid = n => Number.isFinite(n) && n >= 0;
const round = n => Math.round(n * 1000) / 1000;

function stats(values) {
  const sorted = values.filter(valid).sort((a, b) => a - b);
  const n = sorted.length;
  if (!n) return null;
  return {
    count: n,
    median: round((sorted[Math.floor((n-1)/2)] + sorted[Math.floor(n/2)]) / 2),
    p95: round(sorted[Math.ceil(n * 0.95) - 1]),
    worst: round(sorted.at(-1)),
  };
}

function groupKey(run) {
  const {workload, build, phase, cache, pages} = run;
  if (!workloads.includes(workload) || !["dev", "optimized"].includes(build) ||
      !["before", "after"].includes(phase) || !["cold", "warm"].includes(cache) ||
      !["local", "web", "bookmarks"].includes(pages)) throw Error("Invalid workload labels");
  return [workload, cache, pages, build, phase].join("/");
}

function analyze({trace, samples = [], resourceOffsetMs}) {
  if (!Array.isArray(trace) || trace.length > 8192 || !Array.isArray(samples) ||
      !trace.every(t => Array.isArray(t) && t.length === 3 && typeof t[1] === "string" &&
        [t[0], t[2]].every(n => valid(n) && Number.isSafeInteger(n)))) throw Error("Invalid trace");
  const events = new Map();
  // Delayed IPC batches can arrive out of timestamp order.
  for (const [end, name, value] of [...trace].sort((a,b) => a[0] - b[0])) {
    if (!events.has(name)) events.set(name, []);
    events.get(name).push({end, value});
  }
  const rows = name => events.get(name) ?? [];
  if (rows("launch").length !== 1) throw Error("Expected one launch per trace");
  const first = name => rows(name)[0]?.end;
  const elapsed = (start, end) => (first(end) - first(start)) / 1000;
  const cpu = rows("native_cpu_us");
  const start = cpu[0], end = cpu.at(-1);
  const hostCpu = cpu.length > 1 ? 100 * (end.value - start.value) / (end.end - start.end) : null;
  const delays = rows("pointer_delay_us").filter(({value}) => value >= 50000);
  const coincident = {};
  for (const name of spans) {
    const intervals = rows(name);
    coincident[name] = delays.filter(delay => intervals.some(span =>
      span.end >= delay.end - delay.value && span.end - span.value <= delay.end)).length;
  }
  const aligned = valid(resourceOffsetMs) && samples.length > 0 &&
    samples.every(s => valid(s.intervalStartMs) && valid(s.elapsedMs) && s.elapsedMs > s.intervalStartMs);
  const duringStalls = aligned ? samples.filter(s => delays.some(({end, value}) =>
    (s.intervalStartMs + resourceOffsetMs) * 1000 < end &&
    (s.elapsedMs + resourceOffsetMs) * 1000 >= end - value)) : [];
  return {
    rows, samples, duringStalls, aligned, hostCpu, coincident, stalls: delays.length,
    windowMs: elapsed("launch", "window"),
    bookmarksFromLaunchMs: elapsed("launch", "bookmarks_ready"),
    bookmarksBuildMs: rows("bookmarks_build").length === 1 ?
      elapsed("bookmarks_build", "bookmarks_ready") : null,
    bookmarksOpenMs: rows("bookmarks_requested").length === 1 && rows("bookmarks_build").length === 1 ?
      elapsed("bookmarks_requested", "bookmarks_ready") : null,
    // Legacy cumulative samples from different webviews cannot be added.
    ipcCalls: rows("ui_ipc_delta").length ?
      rows("ui_ipc_delta").reduce((sum, row) => sum + row.value, 0) : null,
    capped: trace.length === 8192,
    short: !(rows("ui_queue").at(-1)?.end - first("window") >= 58_000_000),
  };
}

function summarize(runs) {
  const summarizeKeys = (keys, values) => Object.fromEntries(keys.map(key => [key, stats(values(key))]));
  const timingsMs = Object.fromEntries(durations.map(name => [name.replace(/_us$/, ""),
    stats(runs.flatMap(run => run.rows(name).map(row => row.value / 1000)))]));
  const perLaunch = summarizeKeys(["windowMs", "bookmarksFromLaunchMs", "bookmarksBuildMs",
    "bookmarksOpenMs", "ipcCalls", "hostCpu"], key => runs.map(run => run[key]));
  const resourcesFor = source => summarizeKeys(resources, key =>
    runs.flatMap(run => run[source].map(sample => sample[key])));
  const switches = timingsMs.switch_warm;
  return {
    launches: runs.length, capped: runs.filter(run => run.capped).length,
    short: runs.filter(run => run.short).length,
    missingLaunches: Math.max(0, 10 - runs.length),
    missingWarmSwitches: Math.max(0, 100 - (switches?.count ?? 0)),
    missingInputs: Math.max(0, 100 - (timingsMs.input_sample?.count ?? 0)),
    warmSwitchP95Under50ms: switches?.count >= 100 && runs.every(r => !r.short && !r.capped)
      ? switches.p95 < 50 : null,
    perLaunch, timingsMs, resources: resourcesFor("samples"),
    pointerStalls: runs.reduce((sum, run) => sum + run.stalls, 0),
    overlappingStalls: Object.fromEntries(spans.map(key => [key,
      runs.reduce((sum, run) => sum + run.coincident[key], 0)])),
    alignedRuns: runs.filter(run => run.aligned).length,
    resourcesDuringStalls: resourcesFor("duringStalls"),
  };
}

export function report(runs) {
  if (!Array.isArray(runs) || !runs.length) throw Error("Expected an array of runs");
  const groups = new Map();
  for (const run of runs) {
    const key = groupKey(run);
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push(analyze(run));
  }
  return Object.fromEntries([...groups].sort(([a], [b]) => a.localeCompare(b))
    .map(([key, values]) => [key, summarize(values)]));
}

// Compare one variable at a time. Keep missing cells visible even when only
// one workload was captured. Unknown measurements must never become zero.
export function compare(runs) {
  const groups = report(runs);
  const suites = new Set();
  for (const {cache, pages, build, phase} of runs) {
    suites.add([cache, pages, "revision", build].join("/"));
    suites.add([cache, pages, "build", phase].join("/"));
  }
  const result = {};
  for (const suite of [...suites].sort()) {
    const [cache, pages, axis, fixed] = suite.split("/");
    const [from, to] = axis === "revision" ? [fixed + "/before", fixed + "/after"]
      : ["dev/" + fixed, "optimized/" + fixed];
    const rows = {};
    for (const workload of workloads) {
      const prefix = [workload, cache, pages].join("/") + "/";
      const a = groups[prefix + from], b = groups[prefix + to];
      const gaps = [];
      for (const [label, group] of [[from, a], [to, b]]) {
        if (!group) {
          gaps.push(label + " missing");
          continue;
        }
        for (const key of ["missingLaunches", "short", "capped", "missingWarmSwitches", "missingInputs"]) {
          if (group[key]) gaps.push(label + " " + key + "=" + group[key]);
        }
      }
      if (a && b && a.launches !== b.launches) gaps.push("unequal launch counts");
      if (gaps.length) {
        rows[workload] = {gaps};
        continue;
      }
      const changes = {};
      for (const section of ["perLaunch", "timingsMs", "resources"]) {
        changes[section] = {};
        for (const [key, left] of Object.entries(a[section])) {
          const right = b[section][key];
          if (!left || !right || (section === "perLaunch" &&
              (left.count !== a.launches || right.count !== b.launches))) {
            changes[section][key] = null;
            continue;
          }
          const stats = {};
          for (const metric of ["median", "p95", "worst"]) {
            const baseline = left[metric], candidate = right[metric];
            const delta = candidate - baseline;
            stats[metric] = {baseline, candidate, delta: round(delta),
              percent: baseline === 0 ? null : round(100 * delta / baseline)};
          }
          changes[section][key] = {counts: [left.count, right.count], ...stats};
        }
      }
      rows[workload] = {gaps, launchesPerSide: a.launches, changes,
        candidateWarmSwitchP95Under50ms: b.warmSwitchP95Under50ms};
    }
    result[suite] = {from, to, rows};
  }
  return result;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const summarizeRuns = process.argv.includes("--compare") ? compare : report;
    console.log(JSON.stringify(summarizeRuns(JSON.parse(readFileSync(0, "utf8"))), null, 2));
  } catch {
    console.error("Expected labelled startup runs on stdin. See scripts/performance.md.");
    process.exitCode = 1;
  }
}
