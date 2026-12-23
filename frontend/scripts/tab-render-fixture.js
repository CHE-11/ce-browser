// Run as a Passage expression on ui. Only change component props inside the fixture.
(async () => {
  if (document.hidden) throw Error("The browser UI must be visible");
  const dependency = name => performance.getEntriesByType("resource")
    .find(entry => new URL(entry.name).pathname.endsWith("/" + name + ".js")).name;
  const [{default: React}, {default: {createRoot}}, {TabRowsView}, {buildTabRows},
    {reuseTabRows}, {useTabMotion}] = await Promise.all([
    import(dependency("react")), import(dependency("react-dom_client")),
    import("/src/features/Tabs/TabRowsView.tsx"), import("/src/lib/tab-rows.ts"),
    import("/src/lib/tab-render.ts"), import("/src/lib/tab-motion.ts"),
  ]);
  const host = document.createElement("div");
  host.id = "ce-tab-render-fixture";
  host.style.cssText = "display:flex;position:fixed;left:-3000px;top:0;pointer-events:none";
  host.inert = true;
  const root = createRoot(host);
  const drag = {dragging: null, dropIndex: null};
  const base = 1000000000;
  const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
  const groups = [];
  const split = {left: base, right: base + 1, ratio: 0.5};
  function Strip({snapshot, committed}) {
    const shown = useTabMotion(snapshot, false);
    React.useLayoutEffect(() => {
      if (shown === snapshot) committed();
    });
    return React.createElement(TabRowsView, {
      snapshot: shown, rows: buildTabRows(shown.tabs, groups, shown.activeId, shown.split),
      orientation: "horizontal", compact: false, drag,
    });
  }
  const render = (tabs, activeId, size) => new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(Error("Tab commit timeout")), 1500);
    const snapshot = {tabs, groups, activeId, selectedIds: [activeId], split, workspace: "fixture"};
    host.style.width = size + "px";
    root.render(React.createElement(Strip, {key: tabs.length, snapshot, committed() {
      clearTimeout(timer);
      resolve(performance.now());
    }}));
  });
  const row = id => host.querySelector("#tab-" + id);
  const results = [];
  document.body.appendChild(host);
  try {
    for (const count of [5, 10, 15]) {
      let tabs = Array.from({length: count}, (_, index) => ({
        id: base + index, title: "Fixture " + index, url: "ce://history", groupId: null,
        pinned: true, loaded: index < 2, loading: false, progress: 0, favicon: null,
        workspace: "fixture", window: "fixture", audible: false, muted: false, errors: 0,
      }));
      await render(tabs, base, 1200);
      await frame();
      if (host.querySelectorAll("[data-tab-id]").length !== count ||
          !row(base)?.classList.contains("rounded-tr-none") ||
          !row(base + 1)?.classList.contains("rounded-tl-none")) throw Error("Missing pins or split");
      const samples = [];
      const focus = document.activeElement;
      for (let step = 1; step <= 100; step++) {
        const active = base + (step % count);
        const background = base + ((step + 1) % count);
        const label = "Update " + step;
        await frame();
        const start = performance.now();
        tabs = reuseTabRows(tabs, tabs.map(tab => tab.id === background
          ? {...tab, title: label, loaded: true, loading: step % 2 === 0, progress: step % 100}
          : {...tab, loaded: tab.loaded || tab.id === active}));
        const at = await render(tabs, active, step % 2 ? 360 : 1200);
        if (host.querySelectorAll('[aria-selected="true"]').length !== 1 ||
            row(active)?.getAttribute("aria-selected") !== "true" ||
            row(background)?.getAttribute("aria-label") !== label) throw Error("Stale row");
        samples.push(at - start);
      }
      samples.sort((a,b) => a - b);
      results.push({count, commits:samples.length, focusStable:document.activeElement === focus,
        medianMs:(samples[49]+samples[50])/2, p95Ms:samples[94], worstMs:samples[99]});
    }
    return results;
  } finally {
    root.unmount();
    host.remove();
  }
})()
