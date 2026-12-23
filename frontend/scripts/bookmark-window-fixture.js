// Run through Passage eval in the dev "ui" webview. No storage or navigation.
(async () => {
  const dependency = name => performance.getEntriesByType("resource")
    .find(entry => new URL(entry.name).pathname.endsWith("/" + name + ".js")).name;
  const [{default: React}, {default: {createRoot}}, {BookmarkWindow}] = await Promise.all([
    import(dependency("react")), import(dependency("react-dom_client")),
    import("/src/features/Bookmarks/BookmarkWindow.tsx"),
  ]);
  const element = document.createElement("div");
  element.id = "ce-bookmark-window-fixture";
  element.setAttribute("data-bookmark-scroll", "");
  element.style.cssText = "position:fixed;left:-2000px;top:0;width:550px;height:360px;overflow:auto;pointer-events:none";
  const root = createRoot(element);
  const samples = [];
  const wait = () => new Promise(resolve => setTimeout(resolve, 175));
  const check = (value, label) => {
    if (!value) throw new Error("Bookmark fixture failed at " + label);
  };
  document.body.appendChild(element);
  try {
    const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
    const waitForRows = async () => {
      const deadline = performance.now() + 2000;
      do {
        await frame();
        if (element.firstElementChild?.firstElementChild) {
          await frame();
          return;
        }
      } while (performance.now() < deadline);
      throw new Error("Timed out mounting bookmark rows");
    };
    for (const [count, mode] of [[10000, "columns"], [50000, "list"], [50000, "search"], [50000, "cards"], [50000, "headlines"]]) {
      const nodes = Array.from({length: count}, (_, i) => ({id: "fixture-" + i, title: "Bookmark " + i, url: null}));
      let selected = -1;
      const row = (node, index) => React.createElement("div", {
        id: node.id, key: node.id, "data-idx": index,
        style: {height: (index % 97 === 0 ? 88 : {columns: 32, list: 40, headlines: 32, search: 76, cards: 68}[mode]) + "px"},
        onClick: () => { selected = index; },
      }, node.title);
      const render = async (folderId, items = nodes) => {
        root.render(React.createElement(BookmarkWindow, {
          id: "ce-fixture-" + mode, key: mode, nodes: items, mode, folderId,
          className: mode === "cards" ? "grid grid-cols-2 gap-2" : "",
        }, row));
        await waitForRows();
      };
      const start = performance.now();
      await render("fixture-a");
      const timing = { mountMs: +(performance.now() - start).toFixed(1) };
      element.scrollTop = 0;
      await wait();
      const list = element.firstElementChild;
      check(+list.firstElementChild.dataset.idx === 0, mode + " first");
      element.scrollTop = element.scrollHeight / 2;
      await wait();
      const midpoint = list.childElementCount;
      check(midpoint < 100 && +list.firstElementChild.dataset.idx > 0, mode + " midpoint");
      list.firstElementChild.click();
      check(selected === +list.firstElementChild.dataset.idx, mode + " selection");
      if (mode === "list") {
        const intervals = [];
        let last = await frame();
        for (let i = 0; i < 100; i++) {
          element.scrollTop += 120;
          const next = await frame();
          intervals.push(next - last);
          last = next;
        }
        intervals.sort((a, b) => a - b);
        timing.scrollMs = [
          (intervals[49] + intervals[50]) / 2, intervals[94], intervals[99],
        ].map(value => +value.toFixed(1));
        await wait();
        check(+list.firstElementChild.dataset.idx > selected, "scroll advances mounted rows");
        const scroll = element.scrollTop;
        await render("fixture-b");
        check(element.scrollTop === 0, "new folder");
        await render("fixture-a");
        check(Math.abs(element.scrollTop - scroll) < 1, "restore scroll");
      }
      element.scrollTop = element.scrollHeight;
      await wait();
      check(+list.lastElementChild.dataset.idx === count - 1, mode + " last");
      const edited = nodes.slice(0, -1);
      edited[count - 2] = {...edited[count - 2], title: "Updated"};
      await render("fixture-a", edited);
      check(list.lastElementChild.textContent === "Updated", mode + " edit and delete");
      samples.push({mode, count, midpoint, ...timing});
    }
    return samples;
  } finally {
    root.unmount();
    element.remove();
  }
})()
