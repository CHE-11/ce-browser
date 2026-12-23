import type { TabsSnapshot } from "@type/browser";

// Media controls span all windows and workspaces, just like the native scan.
export function hasMediaPages(snapshot: TabsSnapshot) {
  return snapshot.tabs.some(tab => tab.loaded && /^https?:\/\//.test(tab.url));
}

/** Run at most one periodic read at a time. Refresh on return to the foreground. */
export function pollVisible(read: () => Promise<unknown>, interval: number) {
  let timer: number | undefined;
  let pending = false;
  const tick = () => {
    if (pending || document.hidden) return;
    pending = true;
    void read().finally(() => { pending = false; });
  };
  const visibility = () => {
    window.clearInterval(timer);
    if (!document.hidden) {
      tick();
      timer = window.setInterval(tick, interval);
    }
  };
  visibility();
  document.addEventListener("visibilitychange", visibility);
  return () => {
    window.clearInterval(timer);
    document.removeEventListener("visibilitychange", visibility);
  };
}
