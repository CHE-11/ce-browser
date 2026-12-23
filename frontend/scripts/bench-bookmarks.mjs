// All fixtures live in memory. No user history or bookmark files are read.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import ts from "typescript";

function helper(name) {
  const source = readFileSync(new URL("../src/lib/" + name + ".ts", import.meta.url), "utf8");
  const { outputText } = ts.transpileModule(source, {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
  });
  const exports = {};
  new Function("exports", "require", outputText)(exports, () => ({}));
  return exports;
}

const { createOmniboxSource } = helper("omnibox");
const { indexBookmarks, bookmarkRange } = helper("bookmark-window");

function measure(run) {
  const samples = [];
  for (let i = 0; i < 103; i++) {
    const start = performance.now();
    run(i);
    if (i >= 3) samples.push(performance.now() - start);
  }
  samples.sort((a, b) => a - b);
  return {
    median: +((samples[49] + samples[50]) / 2).toFixed(3),
    p95: +samples[94].toFixed(3),
    worst: +samples[99].toFixed(3),
  };
}

for (const [count, pins] of [[0, 0], [0, 5], [10000, 0], [10000, 5], [50000, 5], [50000, 15]]) {
  const links = Array.from({ length: count }, (_, i) => ({
    id: String(i), url: "https://www.example.org/page/" + i, title: "Bookmark " + i,
  }));
  const tabs = Array.from({ length: pins }, (_, id) => ({
    id, url: "https://example.org/" + id, title: "tab" + id, workspace: "default", pinned: true,
  }));
  const tree = { bar: {id: "bar", children: links}, other: {id: "other", children: []} };
  const index = indexBookmarks(tree);
  const source = createOmniboxSource(links, []);
  const check = read => assert.equal(read(tabs.slice(), null).length, count + pins);
  const rebuild = measure(() => check(createOmniboxSource(links, [])));
  const reuse = measure(() => check(source));
  const search = measure(i => index.search(i % 2 ? "example" : "bookmark " + i));
  const range = measure(i => {
    const result = bookmarkRange(count, 1, 40, i * 750, 600, new Map());
    assert.ok(result.end - result.start <= 33);
  });
  console.log(JSON.stringify({ count, pins, unit: "ms", rebuild, reuse, search, range }));
}
