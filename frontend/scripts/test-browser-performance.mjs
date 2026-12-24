import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";
import ts from "typescript";

function loadHelper(name, globals = {}) {
  const source = readFileSync(new URL(`../src/lib/${name}.ts`, import.meta.url), "utf8");
  const exports = {};
  runInNewContext(ts.transpileModule(source, {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
  }).outputText, { exports, ...globals });
  return exports;
}

test("toolbar reserves the last valid height and tolerates unavailable storage", () => {
  const store = new Map();
  const { readToolbarHeight, rememberToolbarHeight } = loadHelper("browser-insets", {
    localStorage: { getItem: key => store.get(key), setItem: (key, value) => store.set(key, value) },
  });
  assert.equal(readToolbarHeight(), 0);
  rememberToolbarHeight(34);
  assert.equal(readToolbarHeight(), 34);
  rememberToolbarHeight(100000);
  assert.equal(readToolbarHeight(), 0);
  assert.equal(loadHelper("browser-insets").readToolbarHeight(), 0);
});

test("a collapsed group retains every member and shows only its active split tab", () => {
  const { buildTabRows } = loadHelper("tab-rows");
  const tabs = Array.from({ length: 100 }, (_, id) => ({ id, groupId: id < 99 ? 1 : 2 }));
  const rows = buildTabRows(tabs, [{ id: 1, collapsed: true }], 44, { left: 44, right: 99 });
  assert.equal(rows.length, 3);
  assert.equal(rows[0].tabs.length, 99);
  assert.equal(rows[1].tab.id, 44);
  assert.equal(rows[1].split, "left");
  assert.equal(rows[2].group, null);
  assert.equal(rows[2].split, "right");
});

test("pointer movement leaves unrelated tab snapshots unchanged and unsubscribes cleanly", () => {
  const handlers = new Map();
  const window = {
    addEventListener: (type, callback) => handlers.set(type, callback),
    removeEventListener: type => handlers.delete(type),
  };
  class Element { closest() { return this; } }
  const target = Object.assign(new Element(), { dataset: { tabId: "1" } });
  const document = { elementsFromPoint: () => [target] };
  const { useTabUnderPointer } = loadHelper("tab-pointer", {
    window, document, Element, HTMLElement: Element,
    require: () => ({ useSyncExternalStore: (subscribe, get) => ({ get, stop: subscribe(() => {}) }) }),
  });
  const first = useTabUnderPointer(1), other = useTabUnderPointer(3);
  const initial = other.get();
  handlers.get("pointermove")({ clientX: 10, clientY: 10 });
  assert.equal(first.get().tabId, 1);
  assert.equal(other.get(), initial);
  first.stop();
  other.stop();
  assert.equal(handlers.size, 0);
});

test("a background update invalidates only the changed tab", () => {
  const { sameFields } = loadHelper("tab-render");
  const tabs = Array.from({ length: 100 }, (_, id) => ({ id, title: "Page", loading: false }));
  const next = tabs.map((tab) => ({ ...tab }));
  next[42].title = "Changed";
  assert.deepEqual(tabs.filter((tab, i) => !sameFields(tab, next[i])).map(t => t.id), [42]);
  assert.equal(sameFields(tabs[0], { ...tabs[0], loading: true }), false);
  assert.equal(sameFields(tabs[0], { ...tabs[0], failure: {} }), false);
  assert.equal(sameFields({ active: false }, { active: true }), false);
});

test("status bar and bottom toolbar reserve their combined height only once", () => {
  const { bottomInset, insetKey } = loadHelper("browser-insets");
  assert.equal(bottomInset(0, 0), 0);
  assert.equal(bottomInset(20, 0), 20);
  assert.equal(bottomInset(0, 32), 32);
  assert.equal(bottomInset(20, 32), 52);
  assert.equal(bottomInset(20, 32) - bottomInset(0, 32), 20);
  assert.equal(insetKey(80, 0, 0, bottomInset(20.25, 31.5)), insetKey(80, 0, 0, 52));
});

test("status bar retains unique known controls and appends new controls in default order", () => {
  const { statusOrder } = loadHelper("../features/Browser/status-bar-order");
  const ids = ["find", "ui-zoom-out", "ui-zoom-reset", "ui-zoom-in", "page-zoom-out", "page-zoom-reset", "page-zoom-in"];
  assert.deepEqual([...statusOrder()], ids);
  assert.deepEqual([...statusOrder(["status-bar-hide", "find", "hide"])], ids);
  assert.deepEqual([...statusOrder(["page-zoom-in", "old", "find", "find"])], [ids[6], ...ids.slice(0, 6)]);
  assert.deepEqual([...statusOrder([...ids].reverse())], [...ids].reverse());
});

test("status widgets preserve empty layouts, visibility, spacers and legacy zoom preferences", () => {
  const legacy = loadHelper("../features/Browser/status-bar-order");
  const { layout, widget, resetLayout } = loadHelper("status-widgets", {
    require: name => name.endsWith("status-bar-order") ? legacy : {},
  });
  const defaults = layout(resetLayout);
  assert.deepEqual(Array.from(defaults, w => w.id), ["find", "hover", "downloads", "ads", "memory", "tabs", "ui", "page"]);
  assert.equal(defaults[2].visibility, "active");
  assert.equal(layout({ statusWidgets: [] }).length, 0);
  assert.equal(layout({ statusBarOrder: ["page-zoom-in", "find"] })[0].id, "page");
  const custom = [
    { ...widget("clock"), display: "icon", visibility: "hidden" },
    widget("space-a"), widget("space-b"), widget("line-a"),
  ];
  const saved = layout({ statusWidgets: [...custom, widget("unknown"), widget("clock")] });
  assert.equal(JSON.stringify(saved), JSON.stringify(custom));
  assert.equal(layout({ statusWidgets: [{ ...widget("downloads"), visibility: "old" }] })[0].visibility, "active");
});

test("every status control can cross the gap and move without changing the saved order", () => {
  const { moveControl, statusOrder } = loadHelper("../features/Browser/status-bar-order");
  const ids = statusOrder();
  const original = [...ids];
  const mids = [25, 710, 750, 790, 840, 880, 920];
  for (const [from, id] of ids.entries()) {
    assert.equal(moveControl(ids, from, mids, mids[from]), ids);
    for (const [to, x] of mids.entries()) {
      const next = moveControl(ids, from, mids, x + (to > from ? 1 : -1));
      assert.equal(next[to], id);
      assert.deepEqual([...next].filter(item => item !== id), original.filter(item => item !== id));
    }
  }
  assert.deepEqual([...ids], original);
});

test("insets ignore transient zero headers and preserve hidden bars", () => {
  const { insetKey } = loadHelper("browser-insets");
  assert.equal(insetKey(0, 0, 0, 0), null);
  assert.equal(insetKey(81.25, 5, 2, 0), insetKey(81.75, 5, 2, 0));
  assert.notEqual(insetKey(82, 5, 2, 0), insetKey(82, 5, 2, 20));
  assert.notEqual(insetKey(82, 5, 2, 0), insetKey(82, 2, 5, 0));
});

test("unchanged rows survive updates and moves while stale fields are replaced", () => {
  const { reuseTabRows } = loadHelper("tab-render");
  const tabs = [{id: 1, title: "A"}, {id: 2, title: "B"}];
  assert.equal(reuseTabRows(tabs, structuredClone(tabs)), tabs);
  const moved = reuseTabRows(tabs, [{id: 2, title: "B"}, {id: 1, title: "C"}]);
  assert.equal(moved[0], tabs[1]);
  assert.notEqual(moved[1], tabs[0]);
  assert.equal(moved[1].title, "C");
  assert.equal(reuseTabRows(moved, []).length, 0);
});

test("windowed columns and variable-height grids reach the last row without mounting the tree", () => {
  const { bookmarkRange } = loadHelper("bookmark-window");
  for (const count of [10000, 50000]) {
    for (const columns of [1, 3, 7]) {
      const sizes = new Map([[1, 80], [14, 60]]);
      const total = Math.ceil(count / columns) * 40 + 60;
      for (const y of [0, 125, 35000, total / 2, total - 400]) {
        const {start, end, before, after} = bookmarkRange(count, columns, 40, y, 400, sizes);
        assert.equal(start % columns, 0);
        assert.ok(before <= y && total - after >= y + 400);
        assert.ok(end - start <= columns * 28);
        if (!y) assert.equal(start, 0);
        if (y === total - 400) assert.equal(end, count);
      }
    }
  }
  assert.equal(bookmarkRange(0, 1, 40, 0, 400, new Map()).end, 0);
});

test("50k indexed bookmarks preserve nested paths, matching, edits and tree order", () => {
  const { indexBookmarks } = loadHelper("bookmark-window");
  const links = Array.from({length: 50000}, (_, id) => ({
    id: String(id), title: "Title " + id, url: "https://example.org/" + id,
  }));
  const folder = {id: "nested", children: links};
  const tree = {
    bar: {id: "bar", children: [{id: "separator", separator: true}, folder]},
    other: {id: "other", children: [{id: "last", title: "title 49999", url: "https://other.example"}]},
  };
  const index = indexBookmarks(tree);
  assert.equal(index.parents.get("49999").index, 49999);
  assert.equal(index.parents.get("separator").parentId, "bar");
  assert.deepEqual(Array.from(index.roots(["49999", "nested", "last", "0"])), ["nested", "last"]);
  assert.deepEqual(Array.from(index.roots(["nested", "bar", "separator", "last"])), ["bar", "last"]);
  assert.deepEqual(Array.from(index.paths.get("nested"), n => n.id), ["bar", "nested"]);
  assert.equal(index.search("   "), null);
  assert.deepEqual(Array.from(index.search(" TITLE 49999 "), h => h.node.id), ["49999", "last"]);
  assert.equal(index.search("EXAMPLE.ORG").length, 50000);
  assert.equal(index.search("/49999")[0].folders[1], folder);
  folder.children = links.slice(0, -1);
  assert.equal(indexBookmarks(tree).search("49999").length, 1);
});

test("omnibox warming preserves ordering and refreshes only tab entries", () => {
  const { createOmniboxSource } = loadHelper("omnibox", { require: () => ({}), URL });
  const links = Array.from({length: 10000}, (_, i) => ({title: "Saved " + i, url: "https://example.org/" + i}));
  const source = createOmniboxSource(links, []);
  assert.equal(source.warm(), false);
  const tabs = [{id: 1, title: "First", url: "https://one.example", workspace: "default"}];
  const first = source(tabs, null);
  assert.equal(source.warm(), true);
  const next = source([{...tabs[0], title: "Updated"}], null);
  assert.equal(next.length, links.length + 1);
  assert.equal(next[0].title, "Updated");
  assert.equal(first[1], next[1]);
  assert.equal(next.at(-1).title, "Saved 9999");
  assert.equal(source(tabs, 1).length, links.length);
});

test("media eligibility includes other workspaces and excludes internal or suspended pages", () => {
  const { hasMediaPages } = loadHelper("visible-poll");
  const tabs = [
    { loaded: true, url: "ce://bookmarks" },
    { loaded: false, url: "https://example.invalid" },
  ];
  assert.equal(hasMediaPages({ tabs }), false);
  tabs.push({ loaded: true, window: "main-2", workspace: "other", url: "http://example.invalid" });
  assert.equal(hasMediaPages({ tabs }), true);
});

test("hidden controls stop polling and slow reads cannot overlap", async () => {
  let tick, change, finish;
  const document = {
    hidden: true,
    addEventListener: (_, listener) => { change = listener; },
    removeEventListener: (_, listener) => { assert.equal(listener, change); change = undefined; },
  };
  const window = {
    setInterval: callback => { tick = callback; return 5; },
    clearInterval: () => { tick = undefined; },
  };
  const { pollVisible } = loadHelper("visible-poll", { document, window });
  let calls = 0;
  const stop = pollVisible(() => {
    calls++;
    return new Promise(resolve => { finish = resolve; });
  }, 2000);
  assert.equal(calls, 0);
  document.hidden = false;
  change();
  tick();
  tick();
  assert.equal(calls, 1);
  document.hidden = true;
  change();
  assert.equal(tick, undefined);
  finish();
  await Promise.resolve();
  document.hidden = false;
  change();
  assert.equal(calls, 2);
  stop();
  finish();
  assert.equal(tick, undefined);
  assert.equal(change, undefined);
});

test("trace counters count each call once and bound input timings without content", () => {
  const { startupSampler } = loadHelper("startup-sample");
  const sampler = startupSampler();
  const totals = { commits: 2, ipc: 7, longTasks: 1, blockedMs: 1.5 };
  sampler.frame(10);
  sampler.frame(27);
  sampler.resetFrame();
  sampler.frame(500);
  sampler.input(460, 455, true);
  sampler.input(470, 465, true);
  for (let i = 0; i < 200; i++) sampler.input(490, 485, false);
  const first = sampler.flush(500, totals, 42, 9);
  assert.deepEqual([...first.counters], [2, 7, 1, 1500, 42000, 9000]);
  assert.equal(first.inputs.length, 32);
  assert.deepEqual([...first.inputs[0]], [10000, 5000]);
  assert.equal(first.pointers.length, 1);
  assert.equal(first.frames.length, 1);
  assert.deepEqual([...first.frames[0]], [473000, 17000]);
  totals.ipc++;
  const second = sampler.flush(1500, totals, 0, 9);
  assert.deepEqual([...second.counters], [0, 1, 0, 0, 0, 0]);
  assert.equal(second.frames.length + second.inputs.length + second.pointers.length, 0);
});
