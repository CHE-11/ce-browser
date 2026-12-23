// Run against an already settled native development window.
import { setTimeout as wait } from "node:timers/promises";

async function sample() {
  const response = await fetch("http://127.0.0.1:1424/call/tree_usage", {
    method: "POST",
    redirect: "error",
    headers: { "Content-Type": "application/json" },
    body: "{}",
    signal: AbortSignal.timeout(5000),
  });
  if (!response.ok) throw new Error(`Passage returned HTTP ${response.status}`);
  const { ok, result } = await response.json();
  if (!ok || !result?.membership || ![
    result.cpuUs, result.uptimeUs, result.workingSetBytes, result.webviewProcesses,
  ].every(value => Number.isSafeInteger(value) && value > 0)) {
    throw new Error("Incomplete process sample");
  }
  const ticks = Object.values(result.cpuTicksByRole ?? {});
  if (!Number.isSafeInteger(result.cpuTicksByRole?.host) ||
      !ticks.every(t => Number.isSafeInteger(t) && t >= 0) ||
      Math.floor(ticks.reduce((a, b) => a + b, 0) / 10) !== result.cpuUs) {
    throw new Error("Missing or inconsistent process role counters");
  }
  return result;
}

const samples = [await sample()];
let elapsed = 0, cpu = 0;
const rates = [];
const roleTicks = new Map();
for (let i = 0; i < 24; i++) {
  await wait(5000);
  const last = samples.at(-1);
  const next = await sample();
  const duration = next.uptimeUs - last.uptimeUs;
  const used = next.cpuUs - last.cpuUs;
  if (duration <= 0) throw new Error("Native runtime restarted");
  samples.push(next);
  if (next.membership !== last.membership) continue;
  if (used < 0) throw new Error("CPU counter decreased");
  for (const [role, ticks] of Object.entries(next.cpuTicksByRole)) {
    const delta = ticks - last.cpuTicksByRole[role];
    if (!Number.isSafeInteger(delta) || delta < 0) throw new Error("Invalid role delta");
    roleTicks.set(role, (roleTicks.get(role) ?? 0) + delta);
  }
  elapsed += duration;
  cpu += used;
  rates.push(100 * used / duration);
}
if (!rates.length) throw new Error("No stable process intervals");
rates.sort((a, b) => a - b);
const memory = samples.map(s => s.workingSetBytes / 1048576);
const counts = samples.map(s => s.webviewProcesses);
console.log(JSON.stringify({
  stableSeconds: elapsed / 1e6,
  excludedIntervals: samples.length - 1 - rates.length,
  webviewProcesses: [Math.min(...counts), Math.max(...counts)],
  summedWorkingSetMiB: [Math.min(...memory), Math.max(...memory)],
  meanCpuPercentOfOneCoreByRole: Object.fromEntries(
    Array.from(roleTicks, ([role, ticks]) => [role, 100 * ticks / (10 * elapsed)]),
  ),
  cpuPercentOfOneCore: {
    mean: 100 * cpu / elapsed,
    median: (rates[Math.floor((rates.length - 1) / 2)] + rates[Math.floor(rates.length / 2)]) / 2,
    p95: rates[Math.ceil(rates.length * 0.95) - 1],
    worst: rates.at(-1),
  },
}, null, 2));
