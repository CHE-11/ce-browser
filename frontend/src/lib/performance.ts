import { startupSampler, trackChromeTimings } from "./startup-sample";

export const traceStartup = "__ceStartupTrace" in window;
let maxInputDelay = 0;
let bookmarkTime = 0;

export function recordBookmarkTime(ms: number) {
  bookmarkTime += ms;
}
const metrics = { commits: 0, ipc: 0, longTasks: 0, blockedMs: 0, shifts: 0, shiftScore: 0 };

export function startPerformanceTracking() {
  if (import.meta.env.DEV) Object.assign(window, { cePerformance: metrics });
  performance.mark("ce-bootstrap");
  const observers: PerformanceObserver[] = [];
  if (traceStartup) {
    const until = performance.now() + 60_000;
    const sampler = startupSampler();
    const stop = location.hash ? undefined : trackChromeTimings(sampler);
    const timer = window.setInterval(() => {
      const sample = sampler.flush(performance.now(), metrics, maxInputDelay, bookmarkTime);
      if (sample.counters.some(Boolean) || sample.frames.length || sample.inputs.length || sample.pointers.length) {
        void import("./browser-client").then(({ reportStartupSample }) => reportStartupSample(sample)).catch(() => {});
      }
      maxInputDelay = 0;
      if (performance.now() >= until) {
        clearInterval(timer);
        stop?.();
        if (!import.meta.env.DEV) observers.forEach(o => o.disconnect());
      }
    }, 1000);
  }
  for (const type of ["longtask", "layout-shift", "event"]) {
    if (!PerformanceObserver.supportedEntryTypes.includes(type)) continue;
    const observer = new PerformanceObserver((list) => {
      for (const entry of list.getEntries()) {
        if (type === "event" && "processingStart" in entry) {
          maxInputDelay = Math.max(maxInputDelay, Number(entry.processingStart) - entry.startTime);
        } else if (type === "longtask") {
          metrics.longTasks++;
          metrics.blockedMs += Math.max(0, entry.duration - 50);
        } else if ("hadRecentInput" in entry && !entry.hadRecentInput && "value" in entry) {
          metrics.shifts++;
          metrics.shiftScore += Number(entry.value);
        }
      }
    });
    observer.observe({ type, buffered: true, ...(type === "event" ? { durationThreshold: 16 } : {}) });
    observers.push(observer);
  }
}

export function recordCommit() {
  if (++metrics.commits === 1) {
    performance.mark("ce-first-commit");
    requestAnimationFrame(() => requestAnimationFrame(() => performance.mark("ce-after-frame")));
  }
}

export function recordIpc() {
  metrics.ipc++;
}

// Sample pairs of painted frames only during initial restoration. A slow
// compositor can stall even when the native event queue and CPU look healthy.
export function sampleRestoreFrames() {
  let timer = 0;
  let frame = 0;
  function sample() {
    if (performance.now() >= 60_000) return;
    timer = window.setTimeout(sample, 700);
    if (document.hidden || frame) return;
    frame = requestAnimationFrame(first => {
      frame = requestAnimationFrame(second => {
        frame = 0;
        if (!document.hidden && second - first >= 50) {
          void import("./browser-client").then(client => client.reportSlowRestoreFrame()).catch(() => {});
        }
      });
    });
  }
  sample();
  return () => {
    clearTimeout(timer);
    cancelAnimationFrame(frame);
  };
}
