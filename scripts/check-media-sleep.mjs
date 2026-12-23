// Exercise the exact tab-sleep predicate inside the running native UI.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

const source = await readFile(new URL("../src-tauri/src/tab_sleep.rs", import.meta.url), "utf8");
const probe = source.match(/fn media_idle\b[^]*?r#"(\(function\(\)\{function busy[^]*?)"#/);
assert.ok(probe, "Could not locate the automatic suspension probe in tab_sleep.rs");

async function exercise(busy) {
  const host = document.createElement("iframe");
  host.hidden = true;
  document.body.append(host);
  let stream, timer, deadline;
  try {
    const parent = host.contentDocument;
    const child = parent.createElement("iframe");
    parent.body.append(child);
    const page = child.contentDocument;
    const video = page.createElement("video");
    video.muted = true;
    page.body.append(video);
    const canvas = page.createElement("canvas");
    canvas.width = canvas.height = 32;
    const context = canvas.getContext("2d");
    stream = canvas.captureStream(20);
    video.srcObject = stream;
    let tick = 0;
    timer = setInterval(() => {
      context.fillStyle = ++tick % 2 ? "red" : "blue";
      context.fillRect(0, 0, 32, 32);
    }, 50);
    async function sample() {
      const before = video.currentTime;
      await video.play();
      while (video.currentTime <= before) {
        await new Promise(resolve => setTimeout(resolve, 50));
        if (!host.isConnected) return;
      }
      return [busy(page), busy(parent)];
    }
    async function run() {
      const empty = busy(parent);
      const playing = await sample();
      video.pause();
      const paused = busy(parent);
      const resumed = await sample();
      video.pause();
      video.remove();
      return { empty, playing, paused, resumed, removed: busy(parent) };
    }
    return await Promise.race([run(), new Promise((_, reject) => {
      deadline = setTimeout(() => reject(new Error("Video playback stalled")), 6000);
    })]);
  } finally {
    clearInterval(timer);
    clearTimeout(deadline);
    stream?.getTracks().forEach(track => track.stop());
    host.remove();
  }
}

const response = await fetch("http://127.0.0.1:1424/call/eval", {
  method: "POST",
  redirect: "error",
  headers: { "Content-Type": "application/json" },
  body: JSON.stringify({ label: "ui", expression: `(${exercise})(document => ${probe[1]})` }),
  signal: AbortSignal.timeout(12000),
});
assert.ok(response.ok, `Passage HTTP ${response.status}`);
const { ok, result } = await response.json();
assert.equal(ok, true);
assert.deepEqual(result, {
  empty: false, playing: [true, true], paused: false, resumed: [true, true], removed: false,
});
console.log("Media probe passed in WebView2", result);
