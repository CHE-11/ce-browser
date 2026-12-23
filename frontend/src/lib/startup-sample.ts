import type { StartupSample } from "@type/browser";

type Timings = StartupSample["frames"];
type Counts = { commits: number; ipc: number; longTasks: number; blockedMs: number };

const us = (ms: number) => Math.max(0, Math.round(ms * 1000));

/** Keep timing only. Never retain input events, keys or pointer positions. */
export function startupSampler() {
  const frames: Timings = [];
  const inputs: Timings = [];
  const pointers: Timings = [];
  let previous = [0, 0, 0, 0, 0];
  let lastFrame = 0;
  let frameSample = -Infinity;
  let pointerSample = -Infinity;

  function add(list: Timings, now: number, ms: number) {
    if (list.length < 32) list.push([now, us(ms)]);
  }

  return {
    frame(now: number) {
      if (lastFrame && now - frameSample >= 100) {
        add(frames, now, now - lastFrame);
        frameSample = now;
      }
      lastFrame = now;
    },
    resetFrame() {
      lastFrame = 0;
    },
    input(now: number, timestamp: number, motion: boolean) {
      if (motion && now - pointerSample < 100) return;
      if (motion) pointerSample = now;
      add(motion ? pointers : inputs, now, now - timestamp);
    },
    flush(now: number, totals: Counts, maxInputMs: number, bookmarkMs: number): StartupSample {
      const next = [totals.commits, totals.ipc, totals.longTasks, us(totals.blockedMs), us(bookmarkMs)];
      const [commits, ipc, tasks, blocked, bookmarks] = next.map((n, i) => n - previous[i]);
      previous = next;
      const drain = (list: Timings): Timings => list.splice(0).map(([at, duration]) => [us(now - at), duration]);
      return {
        counters: [commits, ipc, tasks, blocked, us(maxInputMs), bookmarks],
        frames: drain(frames),
        inputs: drain(inputs),
        pointers: drain(pointers),
      };
    },
  };
}

export function trackChromeTimings(sampler: ReturnType<typeof startupSampler>) {
  let request = 0;
  const paint = (time: number) => {
    if (!document.hidden) sampler.frame(time);
    request = requestAnimationFrame(paint);
  };
  const input = (event: Event) => {
    if (event.isTrusted && !document.hidden) {
      sampler.input(performance.now(), event.timeStamp, event.type === "pointermove");
    }
  };
  const events = ["pointermove", "pointerdown", "keydown", "wheel"];
  for (const name of events) window.addEventListener(name, input, { capture: true, passive: true });
  document.addEventListener("visibilitychange", sampler.resetFrame);
  request = requestAnimationFrame(paint);
  return () => {
    cancelAnimationFrame(request);
    document.removeEventListener("visibilitychange", sampler.resetFrame);
    for (const name of events) window.removeEventListener(name, input, true);
  };
}
