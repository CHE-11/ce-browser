// Passage eval on the native dev UI. All rows and moves stay in memory.
(async () => {
  const dependency = name => performance.getEntriesByType("resource")
    .find(entry => new URL(entry.name).pathname.endsWith("/" + name + ".js")).name;
  const [{default: React}, {default: {createRoot}}, {BookmarksContent}] = await Promise.all([
    import(dependency("react")), import(dependency("react-dom_client")),
    import("/src/features/Bookmarks/Bookmarks.page.tsx"),
  ]);
  const links = Array.from({length: 50000}, (_, i) => ({
    id: "fixture-" + i, title: "Link " + i, url: "ce://history#" + i,
  }));
  const tree = {bar: {id: "bar", title: "Bar", children: links},
    other: {id: "other", title: "Other", children: [
      {id: "fixture-folder", title: "Folder", children: []},
    ]}};
  const moves = [];
  const host = document.createElement("div");
  host.id = "ce-bookmark-input-fixture";
  host.style.cssText = "position:fixed;left:-3000px;top:0;display:flex;width:1300px;height:500px;pointer-events:none";
  const root = createRoot(host);
  const check = (ok, label) => { if (!ok) throw Error("Bookmark input fixture: " + label); };
  const byId = id => host.querySelector("#" + id);
  const row = i => byId("bookmarks-item-fixture-" + i);
  const settle = async () => {
    for (let i = 0; i < 4; i++) await new Promise(resolve => requestAnimationFrame(resolve));
  };
  const click = (node, keys = {}) => node.dispatchEvent(new MouseEvent("click", {bubbles:true, ...keys}));
  const drag = (node, type, dataTransfer, clientY = node.getBoundingClientRect().top + 2) => node.dispatchEvent(new DragEvent(type, {
    bubbles:true, cancelable:true, dataTransfer, clientY,
  }));
  document.body.appendChild(host);
  try {
    const start = performance.now();
    root.render(React.createElement(BookmarksContent, {
      tree, onMove: async (...args) => { moves.push(args); },
    }));
    await settle();
    check(row(0), "initial rows");
    const mountMs = Math.round(performance.now() - start);
    click(row(0));
    await settle();
    click(row(2), {shiftKey:true});
    await settle();
    check(byId("bookmarks-page-selection-count")?.textContent === "3 selected", "range selection");
    click(row(1), {ctrlKey:true});
    await settle();
    check(byId("bookmarks-page-selection-count")?.textContent === "2 selected", "toggle selection");
    window.dispatchEvent(new KeyboardEvent("keydown", {key:"Escape", cancelable:true}));
    await settle();
    check(!byId("bookmarks-page-selection-count") && row(0).ariaSelected === "false", "Escape");
    const column = byId("bookmarks-column-bar-items");
    const source = row(2);
    const data = new DataTransfer();
    drag(source, "dragstart", data);
    const bounds = column.getBoundingClientRect();
    drag(column, "dragover", data, bounds.bottom - 3);
    await settle();
    const scrolled = column.scrollTop;
    check(scrolled > 0, "scroll down on stationary drag");
    drag(column, "dragover", data, bounds.top + 3);
    await settle();
    check(column.scrollTop < scrolled, "reverse drag scroll");
    drag(column, "dragover", data, bounds.top + bounds.height / 2);
    const stopped = column.scrollTop;
    await settle();
    check(column.scrollTop === stopped, "stop scrolling in the middle");
    column.scrollTop = column.scrollHeight;
    await settle();
    check(!source.isConnected && row(49999), "source recycled");
    check(!drag(row(49999), "dragover", data), "accepted drag");
    drag(row(49999), "drop", data);
    await settle();
    check(JSON.stringify(moves) === '[["fixture-2","bar",49999]]', "absolute drop index");
    click(row(49998));
    await settle();
    check(row(49998).ariaSelected === "true", "first click after drop");
    const cancelled = row(49998);
    const next = new DataTransfer();
    drag(cancelled, "dragstart", next);
    column.scrollTop = 0;
    await settle();
    drag(cancelled, "dragend", next);
    await settle();
    click(row(1));
    await settle();
    check(row(1).ariaSelected === "true" && moves.length === 1, "cancelled offscreen drag");
    const hover = new DataTransfer();
    const other = byId("bookmarks-item-other");
    drag(row(1), "dragstart", hover);
    drag(other, "dragover", hover);
    await new Promise(resolve => setTimeout(resolve, 600));
    await settle();
    const folder = row("folder");
    check(folder, "hover opens the sibling column");
    drag(folder, "dragover", hover, folder.getBoundingClientRect().top + 16);
    await new Promise(resolve => setTimeout(resolve, 600));
    await settle();
    const empty = byId("bookmarks-column-fixture-folder-items");
    check(empty, "hover opens nested folder");
    drag(empty, "drop", hover);
    await settle();
    check(JSON.stringify(moves[1]) === '["fixture-1","fixture-folder",null]', "drop into newly opened pane");
    return {rows:links.length, mountMs, shift:true, ctrl:true, escape:true, moves, cancelled:true, scroll:true, hover:true};
  } finally {
    root.unmount();
    host.remove();
  }
})()
