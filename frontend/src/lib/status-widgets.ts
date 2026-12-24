import type { BrowserSettings, StatusWidget } from "@type/browser";
import { getSettings, saveSettings } from "./browser-client";
import { DEFAULT_STATUS_ORDER, statusOrder } from "@/features/Browser/status-bar-order";

export const groups = {
  Essentials: {
    find: "Find in page", hover: "Hovered link", downloads: "Download activity",
    ads: "Ad blocker", memory: "Tab memory", tabs: "Tab count",
    ui: "Browser UI zoom", page: "Page zoom",
  },
  Statistics: {
    sleeping: "Sleeping tabs", speed: "Network speed", reading: "Reading time",
    time: "Browsing time", ram: "Browser RAM usage", free: "System RAM available",
    connection: "Connection status", battery: "Battery saver", progress: "Page load progress", errors: "Page errors",
  },
  Productivity: {
    copy: "Copy URL", screenshot: "Screenshot", reopen: "Reopen closed tab", split: "Split view",
    translate: "Translate", workspace: "Workspace switcher", refresh: "Auto-refresh", audio: "Audio controls",
  },
  Utilities: {
    clock: "Clock", timer: "Pomodoro timer", notes: "Quick notes", dark: "Website dark mode",
    version: "Browser version", scroll: "Scroll position", top: "Back to top",
  },
};
export const names = { ...groups.Essentials, ...groups.Statistics, ...groups.Productivity, ...groups.Utilities };
export type WidgetId = keyof typeof names;
export function widgetName(id: string) {
  return names[id as WidgetId] ?? (id.startsWith("space-") ? "Spacer" : "Separator");
}

export function widget(id: string): StatusWidget {
  return { id, display: "both", visibility: id === "downloads" ? "active" : "always" };
}

export function layout(settings: Pick<BrowserSettings, "statusWidgets" | "statusBarOrder">): StatusWidget[] {
  const seen = new Set<string>();
  const saved = settings.statusWidgets;
  if (saved) {
    const valid = saved.filter(({ id }) => {
      if (seen.has(id) || !(Object.hasOwn(names, id) || /^(space|line)-[\w-]+$/.test(id))) return false;
      seen.add(id);
      return true;
    });
    if (valid.length || !saved.length) return valid.map(w => ({
      id: w.id,
      display: w.display === "icon" || w.display === "text" ? w.display : "both",
      visibility: ["active", "always", "hidden"].includes(w.visibility) ? w.visibility : widget(w.id).visibility,
    }));
  }
  const legacy = statusOrder(settings.statusBarOrder);
  if (legacy.every((id, i) => DEFAULT_STATUS_ORDER[i] === id)) return Object.keys(groups.Essentials).map(widget);
  const ids = [...new Set(legacy.map(id => id.split("-")[0]))];
  ids.splice(1, 0, "hover", "downloads", "ads", "memory", "tabs");
  return ids.map(widget);
}

export const resetLayout = { statusWidgets: null, statusBarOrder: [...DEFAULT_STATUS_ORDER], statusClock24: false };

let pending = Promise.resolve();
export function updateBar(change: (current: BrowserSettings) => Partial<BrowserSettings> | null) {
  pending = pending.then(async () => {
    const current = await getSettings();
    const patch = change(current);
    if (patch) await saveSettings({ ...current, ...patch });
  }).catch((error: unknown) => console.error("Status bar settings", error));
  return pending;
}
