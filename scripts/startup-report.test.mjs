import { test } from "node:test";
import assert from "node:assert/strict";
import { compare, report } from "./startup-report.mjs";

const launch = {
  workload: "full", cache: "cold", pages: "local", build: "dev", phase: "after",
  trace: [[0, "launch", 0], [300000, "window", 0], [60000000, "ui_queue", 1000]],
};
const summarize = run => Object.values(report([run]))[0];

function captures(build, phase, ms, overrides = {}) {
  return Array.from({length: 10}, (_, i) => ({
    ...launch, build, phase, ...overrides,
    trace: [...launch.trace, ...Array.from({length: 10}, (_, j) => [
      [1000000 * (j + 1), "switch_warm", ms * 1000 + i],
      [1000000 * (j + 1), "input_sample_us", 0],
    ]).flat()],
  }));
}

test("comparison keeps build and revision effects separate across all eight workloads", () => {
  const matrix = compare([...captures("dev", "after", 20), ...captures("optimized", "after", 40),
    ...captures("optimized", "before", 50)]);
  const revision = matrix["cold/local/revision/optimized"].rows;
  assert.equal(Object.keys(revision).length, 8);
  assert.equal(revision.empty.gaps.length, 2);
  assert.equal(revision.full.changes.timingsMs.switch_warm.p95.delta, -10);
  assert.equal(revision.full.candidateWarmSwitchP95Under50ms, true);
  assert.equal(revision.full.changes.timingsMs.input_sample.p95.percent, null);
  assert.equal(revision.full.changes.resources.cpuOneCorePercent, null);
  assert.equal(matrix["cold/local/build/after"].rows.full.changes.timingsMs.switch_warm.p95.delta, 20);
});

test("incomplete, unbalanced and mismatched groups cannot produce comparisons", () => {
  const before = captures("optimized", "before", 50);
  const after = captures("optimized", "after", 40);
  for (const other of [after.slice(1), [...after, after[0]], after.map(run => ({...run, cache:"warm"})),
    after.map(run => ({...run, pages:"web"})), after.map(run => ({...run, workload:"combined"})),
    after.map(run => ({...run, trace:run.trace.filter(([, name]) => name !== "ui_queue")})),
    after.map(run => ({...run, trace:run.trace.filter(([, name]) => name !== "input_sample_us")}))]) {
    const row = compare([...before, ...other])["cold/local/revision/optimized"].rows.full;
    assert.ok(row.gaps.length);
    assert.equal(row.changes, undefined);
  }
});

test("builds, revisions, workloads, cache states and page sources stay separate", () => {
  const runs = [launch, { ...launch, cache: "warm" }, { ...launch, build: "optimized" },
    { ...launch, phase: "before" }, { ...launch, pages: "web" }, { ...launch, workload: "pins" }];
  assert.equal(Object.keys(report(runs)).length, 6);
  assert.throws(() => report([{ ...launch, workload: "custom label" }]));
  assert.throws(() => report([{ ...launch, trace: [...launch.trace, ...launch.trace] }]));
});

test("per-launch statistics sum deltas only and tolerate out-of-order arrival", () => {
  const result = summarize({ ...launch, trace: [...launch.trace,
    [500000, "ui_ipc_delta", 2], [700000, "ui_ipc_delta", 5], [801000, "ui_ipc", 5000],
    [2000000, "native_cpu_us", 50000], [1000000, "native_cpu_us", 10000],
    [600000, "bookmarks_ready", 0], [400000, "bookmarks_requested", 0],
    [450000, "bookmarks_build", 0], [800000, "unknown-sensitive-label", 42],
  ]});
  assert.equal(result.perLaunch.ipcCalls.median, 7);
  assert.equal(result.perLaunch.hostCpu.median, 4);
  assert.equal(result.perLaunch.bookmarksBuildMs.median, 150);
  assert.equal(result.perLaunch.bookmarksOpenMs.median, 200);
  assert.equal(result.perLaunch.bookmarksFromLaunchMs.median, 600);
  assert.equal(result.missingInputs, 100);
  assert.equal(result.warmSwitchP95Under50ms, null);
  assert.equal(JSON.stringify(result).includes("sensitive"), false);
});

test("native switch budgets use nearest-rank p95 and flag incomplete runs", () => {
  const trace = [...launch.trace];
  for (let i = 1; i <= 100; i++) trace.push([i * 110000, "switch_warm", i * 1000]);
  const measured = summarize({ ...launch, trace });
  assert.deepEqual(measured.timingsMs.switch_warm, {count:100, median:50.5, p95:95, worst:100});
  assert.equal(measured.warmSwitchP95Under50ms, false);
  assert.equal(measured.missingLaunches, 9);
  const short = summarize({ ...launch, trace: trace.filter(([,name]) => name !== "ui_queue") });
  assert.equal(short.short, 1);
  assert.equal(short.warmSwitchP95Under50ms, null);
});

test("stall overlap uses per-run intervals and requires explicit resource alignment", () => {
  const run = { ...launch, trace: [...launch.trace,
    [1500000, "pointer_delay_us", 51000], [1455000, "sync_scan", 10000],
    [1560000, "create_view", 10000], [1505000, "pointer_delay_us", 49000],
  ], samples: [
    { intervalStartMs: 0, elapsedMs: 1000, cpuOneCorePercent: 20 },
    { intervalStartMs: 1000, elapsedMs: 2000, cpuOneCorePercent: 50 },
  ] };
  const result = summarize({ ...run, resourceOffsetMs: 1000 });
  assert.equal(result.pointerStalls, 1);
  assert.equal(result.overlappingStalls.sync_scan, 1);
  assert.equal(result.overlappingStalls.create_view, 0);
  assert.equal(result.resourcesDuringStalls.cpuOneCorePercent.worst, 20);
  assert.equal(result.resourcesDuringStalls.busiestGpuEnginePercent, null);
  assert.equal(summarize(run).resourcesDuringStalls.cpuOneCorePercent, null);
});
