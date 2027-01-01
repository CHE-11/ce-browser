import { reuseTabRows } from "./tab-render";
import { hasMediaPages } from "./visible-poll";
import { useEffect, useLayoutEffect, useMemo, useState } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import type { BookmarkNode, BookmarkTree, BrowserSettings, ClosedEntry, DownloadItem, PageRules, ScriptFile, TabsSnapshot } from "../../../types/browser";
import { applyFontPreview, applyThemePreview, publishAppearance, publishFont } from "./appearance";
import { applyChromeMetrics } from "./chrome-metrics";
import { formatKeys } from "./shortcut-keys";
import {
  listDatasets,
  onDatasetsChanged,
  currentWindowLabel as browserWindowLabel,
  getPageRules,
  getScripting,
  getSettings,
  onFontPreview,
  onThemePreview,
  listBookmarks,
  listDownloads,
  computerName,
  listExtensionActions,
  listExtensions,
  listHistory,
  listRecentlyClosed,
  listShortcuts,
  listTabs,
  onBookmarksChanged,
  onDownloadsChanged,
  onDownloadProgress,
  onFaviconsChanged,
  listHostExtensions,
  onExtensionActionsChanged,
  onExtensionsChanged,
  onHostExtensionsChanged,
  onHistoryChanged,
  onPageRulesChanged,
  onScriptingChanged,
  onSettingsChanged,
  onShortcutsChanged,
  onSidePanelsLayout,
  onTabsChanged,
  onUpdateStatus,
  siteFavicons,
  updateStatus,
} from "./browser-client";
import { faviconKey } from "./format";
import { publishZoom } from "./zoom";

type LiveSlot<T> = {
  value: T | null;
  error: string | null;
  listeners: Set<(value: T | null, error: string | null) => void>;
  started: boolean;
};

const liveSlots = new Map<string, LiveSlot<unknown>>();

function liveSlot<T>(key: string): LiveSlot<T> {
  let slot = liveSlots.get(key) as LiveSlot<T> | undefined;
  if (!slot) {
    slot = { value: null, error: null, listeners: new Set(), started: false };
    liveSlots.set(key, slot as LiveSlot<unknown>);
  }
  return slot;
}

function publishLive<T>(slot: LiveSlot<T>, value: T | null, error: string | null) {
  slot.value = value;
  slot.error = error;
  for (const listener of slot.listeners) {
    listener(value, error);
  }
}

/**
 * Loads a value once per webview and keeps it current from a change event.
 * A later subscriber sees the value on its first render.
 */
function useLiveValue<T>(key: string, load: () => Promise<T>, subscribe: (handler: (value: T) => void) => Promise<UnlistenFn>) {
  return useSelectedLiveValue(key, load, subscribe, identity<T>);
}

function identity<T>(value: T) {
  return value;
}

function useSelectedLiveValue<T, Selected>(
  key: string,
  load: () => Promise<T>,
  subscribe: (handler: (value: T) => void) => Promise<UnlistenFn>,
  select: (value: T) => Selected,
) {
  const slot = liveSlot<T>(key);
  const [value, setValue] = useState<Selected | null>(() =>
    slot.value === null ? null : select(slot.value));
  const [error, setError] = useState<string | null>(slot.error);

  useEffect(() => {
    const listener = (next: T | null, nextError: string | null) => {
      setValue(next === null ? null : select(next));
      setError(nextError);
    };
    slot.listeners.add(listener);
    listener(slot.value, slot.error);
    if (!slot.started) {
      slot.started = true;
      let sawEvent = false;
      void subscribe((next) => {
        sawEvent = true;
        publishLive(slot, next, null);
      });
      load()
        .then((next) => {
          if (!sawEvent) {
            publishLive(slot, next, null);
          }
        })
        .catch((reason: unknown) => {
          if (!sawEvent && slot.value === null) {
            publishLive(slot, null, String(reason));
          }
        });
    }
    return () => {
      slot.listeners.delete(listener);
    };
  }, [key, load, subscribe, slot, select]);

  /** The first load finished, with a value or an error. */
  const loaded = value !== null || error !== null;
  return { value, error, loaded };
}

const EMPTY_TABS: TabsSnapshot = {
  tabs: [],
  activeId: null,
  selectedIds: [],
  canReopen: false,
  fullscreen: false,
  windows: [],
  groups: [],
  workspaces: [],
};

function currentWindowLabel() {
  try {
    return browserWindowLabel();
  } catch {
    return "main";
  }
}

function subscribeTabs(handler: (snapshot: TabsSnapshot) => void): Promise<UnlistenFn> {
  const tabs = onTabsChanged((next) => {
    const current = liveSlot<TabsSnapshot>("tabs").value;
    handler(current ? { ...next, tabs: reuseTabRows(current.tabs, next.tabs) } : next);
  });
  const layout = onSidePanelsLayout((next) => {
    const current = liveSlot<TabsSnapshot>("tabs").value;
    if (!current) {
      return;
    }
    handler({
      ...current,
      windows: (current.windows ?? []).map((window) =>
        window.label === next.label ? { ...window, sidePanels: next.sidePanels } : window,
      ),
    });
  });
  return Promise.all([tabs, layout]).then(([stopTabs, stopLayout]) => () => {
    stopTabs();
    stopLayout();
  });
}

export function useMediaPagesAvailable() {
  const { value, error } = useSelectedLiveValue("tabs", listTabs, subscribeTabs, hasMediaPages);
  return value ?? (error !== null);
}

export function useTabs() {
  const live = useLiveValue("tabs", listTabs, subscribeTabs);
  const snapshot = live.value ?? EMPTY_TABS;
  const label = currentWindowLabel();
  return useMemo(() => windowSnapshot(snapshot, label, live.loaded), [snapshot, label, live.loaded]);
}

function windowSnapshot(snapshot: TabsSnapshot, label: string, loaded: boolean) {
  const mine = snapshot.windows?.find((item) => item.label === label);
  const workspace = mine?.workspace ?? "default";
  /** Every tab in this window, across workspaces. */
  const windowTabs = snapshot.tabs.filter((tab) => (tab.window || "main") === label);
  const tabs = windowTabs.filter((tab) => (tab.workspace || "default") === workspace);
  const activeId = mine ? mine.activeId : label === "main" ? snapshot.activeId : null;
  const fullscreen = mine ? mine.fullscreen : label === "main" && snapshot.fullscreen;
  const selection = snapshot.selectedIds ?? [];
  const visibleIds = selection.length > 1 ? new Set(tabs.map((tab) => tab.id)) : null;
  const selectedIds = selection.filter((id) => visibleIds ? visibleIds.has(id) : tabs.some((tab) => tab.id === id));
  const groups = (snapshot.groups ?? []).filter((group) => group.window === label);
  return {
    ...snapshot,
    tabs,
    windowTabs,
    activeId,
    fullscreen,
    workspace,
    workspaces: snapshot.workspaces ?? [],
    split: mine?.split ?? null,
    devtools: mine?.devtools ?? null,
    viewport: mine?.viewport ?? null,
    peekUrl: mine?.peekUrl ?? null,
    scriptingPanel: mine?.scriptingPanel ?? false,
    shoppingPanel: mine?.shoppingPanel ?? false,
    hostPanel: mine?.hostPanel ?? "",
    sidePanelWidth: mine?.sidePanelWidth ?? 0,
    sidePanelEdge: mine?.sidePanelEdge === "left" || mine?.sidePanelEdge === "right" ? mine.sidePanelEdge : "",
    sidePanels: mine?.sidePanels ?? [],
    groups,
    selectedIds: selectedIds.length > 0 ? selectedIds : activeId === null ? [] : [activeId],
    loaded,
  };
}

export type WindowTabsState = ReturnType<typeof useTabs>;

/** Recently closed tabs and groups, newest first. Refreshes whenever the tabs change. */
export function useRecentlyClosed() {
  const [entries, setEntries] = useState<ClosedEntry[] | null>(null);
  useEffect(() => {
    let disposed = false;
    const load = () =>
      void listRecentlyClosed()
        .then((list) => {
          if (!disposed) {
            setEntries(list);
          }
        })
        .catch(() => {
          if (!disposed) {
            setEntries([]);
          }
        });
    load();
    const unlisten = onTabsChanged(load);
    return () => {
      disposed = true;
      void unlisten.then((stop) => stop());
    };
  }, []);
  return entries;
}

export function useBookmarksState() {
  const { value, loaded } = useLiveValue("bookmarks", listBookmarks, onBookmarksChanged);
  return { tree: value, loaded };
}

export function useBookmarks() {
  return useBookmarksState().tree;
}

// One subscription and at most one in-flight lookup per host per webview.
const iconCache = new Map<string, string>();
const pendingIcons = new Set<string>();
const iconListeners = new Set<(host: string, data: string) => void>();
let observingIcons = false;

function publishIcon(host: string, data: string) {
  if (iconCache.get(host) === data) return;
  if (iconCache.size >= 512) iconCache.delete(iconCache.keys().next().value!);
  iconCache.set(host, data);
  for (const listener of iconListeners) listener(host, data);
}

export function useSiteFavicons(urls: (string | null | undefined)[]) {
  const [icons, setIcons] = useState<Record<string, string>>({});
  const requestKey = urls.join("\n");
  useEffect(() => {
    if (!observingIcons) {
      observingIcons = true;
      void onFaviconsChanged(({ host, dataUrl }) => publishIcon(host, dataUrl))
        .catch(() => { observingIcons = false; });
    }
    const wanted = new Map<string, string>();
    for (const url of requestKey.split("\n")) {
      const host = faviconKey(url);
      if (host && !wanted.has(host)) wanted.set(host, url);
    }
    let frame = 0;
    const changes = new Map<string, string>();
    const receive = (host: string, data: string) => {
      if (!wanted.has(host)) return;
      changes.set(host, data);
      if (!frame) frame = requestAnimationFrame(() => {
        frame = 0;
        const patch = Object.fromEntries(changes);
        changes.clear();
        setIcons(previous => ({ ...previous, ...patch }));
      });
    };
    iconListeners.add(receive);
    const cached: Record<string, string> = {};
    const missing: string[] = [];
    for (const host of wanted.keys()) {
      const data = iconCache.get(host);
      if (data) cached[host] = data;
      else if (!pendingIcons.has(host)) {
        pendingIcons.add(host);
        missing.push(host);
      }
    }
    setIcons(cached);
    if (missing.length) {
      void siteFavicons(missing.map(host => wanted.get(host)!)).then(found => {
        for (const [host, data] of Object.entries(found)) {
          if (!iconCache.has(host)) publishIcon(host, data);
        }
      }).catch(() => {}).finally(() => {
        for (const host of missing) pendingIcons.delete(host);
      });
    }
    return () => {
      iconListeners.delete(receive);
      cancelAnimationFrame(frame);
    };
  }, [requestKey]);
  return icons;
}

let computerNameCache: string | null = null;
let computerNameRequest: Promise<string> | null = null;

/** Windows name of this PC. Null until the first read finishes. */
export function useComputerName() {
  const [name, setName] = useState<string | null>(computerNameCache);

  useEffect(() => {
    let live = true;
    if (computerNameCache !== null) {
      setName(computerNameCache);
      return;
    }
    computerNameRequest ??= computerName();
    void computerNameRequest
      .then((value) => {
        computerNameCache = value;
        if (live) {
          setName(value);
        }
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, []);

  return name;
}

function subscribeDownloads(handler: (items: DownloadItem[]) => void): Promise<UnlistenFn> {
  const changes = onDownloadsChanged(handler);
  const progress = onDownloadProgress((update) => {
    const items = liveSlot<DownloadItem[]>("downloads").value;
    if (!items) return;
    const index = items.findIndex((item) => item.id === update.id && item.startedAt === update.startedAt);
    const current = items[index];
    // A late progress message must never replace a paused or finished row.
    if (current?.state !== "inProgress" || update.receivedBytes < current.receivedBytes) return;
    const next = items.slice();
    next[index] = update;
    handler(next);
  });
  return Promise.all([changes, progress]).then(([stopChanges, stopProgress]) => () => {
    stopChanges();
    stopProgress();
  });
}

export function useDownloadsState() {
  const { value, loaded } = useLiveValue("downloads", listDownloads, subscribeDownloads);
  return { downloads: value ?? [], loaded };
}

export function useDownloads() {
  return useDownloadsState().downloads;
}

/** Version, waiting update and check state. Refreshes while an update check runs. */
export function useUpdateStatus() {
  return useLiveValue("update-status", updateStatus, onUpdateStatus).value;
}

export function useHistoryState() {
  const { value, loaded } = useLiveValue("history", listHistory, onHistoryChanged);
  return { history: value ?? [], loaded };
}

export function useHistory() {
  return useHistoryState().history;
}

export function useExtensions() {
  const { value, error, loaded } = useLiveValue("extensions", listExtensions, onExtensionsChanged);
  return { extensions: value?.extensions ?? [], error, loaded, notice: value?.notice ?? null };
}

/** Icon, badge text, and tooltip extensions have set on their toolbar buttons. */
export function useExtensionActions() {
  const { value } = useLiveValue("extension-actions", listExtensionActions, onExtensionActionsChanged);
  return value ?? [];
}

export function useHostExtensions() {
  const { value, error, loaded } = useLiveValue("host-extensions", listHostExtensions, onHostExtensionsChanged);
  return { extensions: value ?? [], error, loaded };
}

/** Saved datasets. */
export function useDatasets() {
  const { value, loaded, error } = useLiveValue("datasets", listDatasets, onDatasetsChanged);
  return { snapshot: value, loaded, error };
}

export function useSettingsState() {
  const { value, loaded } = useLiveValue("settings", getSettings, onSettingsChanged);
  return { settings: value, loaded };
}

/** Only advertise the first matching action, as the native shortcut dispatcher does. */
export function useShortcutLabel(action: string) {
  const { value } = useLiveValue("shortcuts", listShortcuts, onShortcutsChanged);
  const binding = value?.find(row => row.action === action);
  if (!binding?.keys.length) return "";
  const keys = binding.keys.join(" ");
  return value?.find(row => row.keys.join(" ") === keys) === binding ? formatKeys(binding.keys) : "";
}

export function usePageRules(): PageRules | null {
  return useLiveValue("page-rules", getPageRules, onPageRulesChanged).value;
}

export function useScripting(): ScriptFile | null {
  return useLiveValue("scripting", getScripting, onScriptingChanged).value;
}

export function useSettings(): BrowserSettings | null {
  return useSettingsState().settings;
}

/**
 * Applies theme, color mode, UI font and UI zoom from settings to this webview. `loaded` turns true in
 * the same commit that publishes the saved appearance, or when settings fail to load.
 */
export function useAppearanceState() {
  const { settings, loaded } = useSettingsState();
  useLayoutEffect(() => {
    if (!settings) {
      return;
    }
    publishAppearance(settings.theme, settings.colorMode);
    publishFont(settings.uiFont);
    publishZoom(settings.uiZoom);
    applyChromeMetrics(settings);
  }, [settings]);
  useEffect(() => {
    const unlisten = onThemePreview((preview) => applyThemePreview(preview.theme, preview.commit));
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, []);
  useEffect(() => {
    const unlisten = onFontPreview((preview) => applyFontPreview(preview.font, preview.commit));
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, []);
  return { settings, loaded };
}

export function useAppearanceFromSettings() {
  return useAppearanceState().settings;
}

export function flattenBookmarks(tree: BookmarkTree | null) {
  const links: { id: string; title: string; url: string }[] = [];
  const walk = (nodes: BookmarkTree["bar"][] | null) => {
    for (const node of nodes ?? []) {
      if (node.url) {
        links.push({ id: node.id, title: node.title, url: node.url });
      } else {
        walk(node.children);
      }
    }
  };
  if (tree) {
    walk([tree.bar, tree.other]);
  }
  return links;
}

export const BOOKMARK_DRAG_TYPE = "application/x-ce-bookmark";

export type BookmarkDropPlace = "before" | "into" | "after";

const ROOT_FOLDERS = new Set(["bar", "other"]);

/** Where a dragged bookmark lands on `node`. Roots only accept a drop inside. */
export function bookmarkDropPlace(
  event: { currentTarget: Element; clientX: number; clientY: number },
  node: BookmarkNode,
  axis: "x" | "y",
): BookmarkDropPlace {
  const rect = event.currentTarget.getBoundingClientRect();
  const size = axis === "x" ? rect.width : rect.height;
  const offset = axis === "x" ? event.clientX - rect.left : event.clientY - rect.top;
  const ratio = size <= 0 ? 0.5 : offset / size;
  const folder = !node.url && !node.separator;
  if (ROOT_FOLDERS.has(node.id) || !folder) {
    if (ROOT_FOLDERS.has(node.id)) {
      return "into";
    }
    return ratio > 0.5 ? "after" : "before";
  }
  if (ratio < 0.25) {
    return "before";
  }
  if (ratio > 0.75) {
    return "after";
  }
  return "into";
}

export function findBookmarkParent(tree: BookmarkTree | null, id: string): { parentId: string; index: number } | null {
  if (!tree) {
    return null;
  }
  const search = (node: BookmarkNode): { parentId: string; index: number } | null => {
    const children = node.children ?? [];
    const index = children.findIndex((child) => child.id === id);
    if (index >= 0) {
      return { parentId: node.id, index };
    }
    for (const child of children) {
      const found = search(child);
      if (found) {
        return found;
      }
    }
    return null;
  };
  return search(tree.bar) ?? search(tree.other);
}

/** True when `id` is `ancestorId` or sits inside that folder. */
export function bookmarkContains(tree: BookmarkTree | null, ancestorId: string, id: string): boolean {
  const ancestor = findFolder(tree, ancestorId);
  if (!ancestor) {
    return false;
  }
  if (ancestor.id === id) {
    return true;
  }
  const walk = (node: BookmarkNode): boolean => (node.children ?? []).some((child) => child.id === id || walk(child));
  return walk(ancestor);
}

/** Drops selected descendants so deleting a folder does not also delete its children one by one. */
export function bookmarkRootsOf(tree: BookmarkTree | null, ids: string[]) {
  const selected = new Set(ids);
  return ids.filter((id) => {
    let parent = findBookmarkParent(tree, id);
    while (parent) {
      if (selected.has(parent.parentId)) {
        return false;
      }
      parent = findBookmarkParent(tree, parent.parentId);
    }
    return true;
  });
}

export function findFolder(tree: BookmarkTree | null, id: string): BookmarkTree["bar"] | null {
  if (!tree) {
    return null;
  }
  const search = (node: BookmarkTree["bar"]): BookmarkTree["bar"] | null => {
    if (node.id === id) {
      return node;
    }
    for (const child of node.children ?? []) {
      const found = search(child);
      if (found) {
        return found;
      }
    }
    return null;
  };
  return search(tree.bar) ?? search(tree.other);
}

export function listFolders(tree: BookmarkTree | null) {
  const folders: { id: string; title: string; depth: number }[] = [];
  const walk = (node: BookmarkTree["bar"], depth: number) => {
    if (node.separator || node.url) {
      return;
    }
    folders.push({ id: node.id, title: node.title, depth });
    for (const child of node.children ?? []) {
      walk(child, depth + 1);
    }
  };
  if (tree) {
    walk(tree.bar, 0);
    walk(tree.other, 0);
  }
  return folders;
}
