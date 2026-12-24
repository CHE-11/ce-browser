import { useEffect, useState } from "react";
import {
  Search, Link, Download, Shield, MemoryStick, PanelsTopLeft, Moon, Gauge, BookOpen,
  Hourglass, Cpu, Database, Wifi, Battery, Loader, TriangleAlert, Copy, Camera, Undo2,
  Columns2, Languages, Layers, RefreshCw, Volume2, Clock, Timer, NotebookPen, Eclipse,
  Info, ArrowDownUp, ArrowUp, Monitor, ZoomIn, type LucideIcon,
} from "lucide-react";
import type { BrowserSettings, PopupKind, StatusWidget, TabInfo } from "@type/browser";
import { useDownloads, usePageRules, useTabs, useUpdateStatus } from "./use-browser";
import { useAdblockStats } from "@/built_in_extensions/ad-blocker/use-adblock-stats";
import { useNetworkSpeed } from "@/built_in_extensions/network-speed/use-network-speed";
import { siteKey, controlFor } from "@/built_in_extensions/page-controls/site";
import { capturable, tabParams } from "@/built_in_extensions/shared";
import { formatBytes, formatDuration, formatRate, useHoverText, useStatus } from "@/components/StatusPopover";
import { pollVisible } from "./visible-poll";
import * as client from "./browser-client";
import { updateBar, type WidgetId } from "./status-widgets";

type Control = {
  icon: LucideIcon;
  text: string;
  active: boolean;
  disabled?: boolean;
  run: (anchor: HTMLElement) => unknown;
};

const session = 25 * 60;
export function useStatusWidgets(items: StatusWidget[], settings: BrowserSettings, tab: TabInfo | undefined, find: () => void) {
  const enabled = (id: WidgetId) => items.some(item => item.id === id && item.visibility !== "hidden");
  const tabs = useTabs();
  const status = useStatus();
  const hover = useHoverText(tab?.id ?? null);
  const blocked = useAdblockStats(enabled("ads") ? tab?.id ?? null : null);
  const downloads = useDownloads().filter(d => d.state === "inProgress").length;
  const page = status?.pages.find(p => p.id === tab?.id);
  const memory = page?.tabUsed ?? page?.tabHeap;
  const sleeping = tabs.windowTabs.filter(t => t.sleeping).length;
  const workspace = tabs.workspaces.find(w => w.id === tabs.workspace);
  const update = useUpdateStatus();
  const network = useNetworkSpeed(enabled("speed") || enabled("connection"));
  const host = siteKey(tab?.url);
  const rules = usePageRules();
  const dark = controlFor(rules, host).dark.enabled;
  const web = capturable(tab?.url);
  const [minutes, setMinutes] = useState<number>();
  const [scroll, setScroll] = useState<number>();
  const readId = enabled("reading") && web && !tab?.loading ? tab?.id : undefined;
  const scrollId = enabled("scroll") || items.some(i => i.id === "top" && i.visibility === "active") ? tab?.id : undefined;
  useEffect(() => {
    setMinutes(undefined);
    if (!readId) return;
    let live = true;
    void client.readingStats(readId).then(r => { if (live) setMinutes(r.minutes); }).catch(() => {});
    return () => { live = false; };
  }, [readId, tab?.url]);
  useEffect(() => {
    setScroll(undefined);
    if (!scrollId) return;
    let live = true;
    const stop = pollVisible(async () => {
      const value = await client.pageScroll(scrollId).catch(() => undefined);
      if (live) setScroll(value);
    }, 500);
    return () => { live = false; stop(); };
  }, [scrollId, tab?.url]);

  const [now, setNow] = useState(Date.now);
  const [remaining, setRemaining] = useState(session);
  const [end, setEnd] = useState(0);
  const ticking = enabled("clock") || !!end;
  useEffect(() => {
    if (!ticking) return;
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [ticking]);
  useEffect(() => {
    if (end && now >= end) {
      setEnd(0);
      setRemaining(session);
      void client.showNotice("Focus session complete");
    }
  }, [now, end]);
  const left = end ? Math.max(0, Math.ceil((end - now) / 1000)) : remaining;
  const toggleTimer = () => {
    if (end) { setRemaining(left || session); setEnd(0); }
    else { setNow(Date.now()); setEnd(Date.now() + remaining * 1000); }
  };
  const popup = (kind: PopupKind, mode?: string) => (anchor: HTMLElement) => {
    const params = new URLSearchParams(mode ? { mode } : tab ? tabParams(tab) : "");
    if (kind === "ad-blocker" && tab) params.set("host", new URL(tab.url).hostname);
    if (kind === "page-capture") {
      params.set("fullPage", String(settings.pageCapture.fullPage));
      params.set("loadLazy", String(settings.pageCapture.loadLazy));
    }
    return client.openPopup(kind, anchor, { params: params.toString() });
  };
  const stats = popup("status");
  const count = tabs.windowTabs.length;
  const interval = tab?.refreshSecs ?? 0;
  const connection = !network.online ? "Offline" : network.kind === "wifi" ? "Wi-Fi" : network.kind === "ethernet" ? "Ethernet" : "Online";
  const controls: Record<WidgetId, Control> = {
    find: { icon: Search, text: "Find", active: !!tab, disabled: !tab, run: find },
    hover: { icon: Link, text: hover, active: !!hover, run: () => hover && client.copyText(hover) },
    downloads: { icon: Download, text: String(downloads), active: !!downloads, run: popup("downloads") },
    ads: { icon: Shield, text: String(blocked), active: !!blocked, disabled: !host, run: popup("ad-blocker") },
    memory: { icon: MemoryStick, text: memory != null ? formatBytes(memory) : "—", active: !!memory, run: stats },
    tabs: { icon: PanelsTopLeft, text: count + (count === 1 ? " tab" : " tabs"), active: count > 1, run: popup("tab-search") },
    ui: { icon: Monitor, text: "UI", active: settings.uiZoom !== 100, run: stats },
    page: { icon: ZoomIn, text: "Page", active: !!tab && tab.zoom !== 1, run: stats },
    sleeping: { icon: Moon, text: String(sleeping), active: !!sleeping, run: popup("status-bar", "sleeping") },
    speed: { icon: Gauge, text: "↓ " + formatRate(network.downBps) + " ↑ " + formatRate(network.upBps), active: !!(network.downBps || network.upBps), run: popup("network-speed") },
    reading: { icon: BookOpen, text: minutes == null ? "—" : minutes + " min", active: !!minutes, disabled: !web, run: popup("reading") },
    time: { icon: Hourglass, text: formatDuration(page?.tabSessionMs ?? 0), active: !!page, run: stats },
    ram: { icon: Cpu, text: status?.appUsed ? formatBytes(status.appUsed) : "—", active: !!status?.appUsed, run: stats },
    free: { icon: Database, text: status?.systemTotal ? formatBytes(status.systemTotal - status.systemUsed) + " free" : "—", active: !!status?.systemTotal, run: stats },
    connection: { icon: Wifi, text: connection, active: network.online, run: popup("network-speed") },
    battery: { icon: Battery, text: status?.batterySaver ? "Saver on" : "Saver off", active: !!status?.batterySaver, run: stats },
    progress: { icon: Loader, text: (tab?.loading ? tab.progress : tab ? 100 : 0) + "%", active: !!tab?.loading, run: stats },
    errors: { icon: TriangleAlert, text: String(tab?.errors ?? 0), active: !!tab?.errors, disabled: !tab, run: () => tab && client.openDevtools(tab.id) },
    copy: { icon: Copy, text: "Copy URL", active: !!tab, disabled: !tab, run: () => tab && client.copyText(tab.url).then(() => client.showNotice("Address copied")) },
    screenshot: { icon: Camera, text: "Screenshot", active: web, disabled: !web, run: popup("page-capture") },
    reopen: { icon: Undo2, text: "Reopen", active: tabs.canReopen, disabled: !tabs.canReopen, run: () => client.reopenClosedTab() },
    split: { icon: Columns2, text: tabs.split ? "Split on" : "Split", active: !!tabs.split, disabled: !tabs.split && (!tab || tab.pinned), run: popup("status-bar", "split") },
    translate: { icon: Languages, text: "Translate", active: web, disabled: !web, run: popup("translate") },
    workspace: { icon: Layers, text: workspace?.name ?? "Default", active: tabs.workspaces.length > 1, run: popup("workspaces") },
    refresh: { icon: RefreshCw, text: interval ? interval + "s" : "Refresh off", active: !!interval, disabled: !web, run: popup("page-controls") },
    audio: { icon: Volume2, text: "Audio", active: tabs.windowTabs.some(t => t.audible || t.muted), run: popup("media-hub") },
    clock: { icon: Clock, text: new Date(now).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: !settings.statusClock24 }), active: true, run: () => updateBar(s => ({ statusClock24: !s.statusClock24 })) },
    timer: { icon: Timer, text: (end ? "Pause " : "Start ") + Math.floor(left / 60) + ":" + String(left % 60).padStart(2, "0"), active: !!end || remaining !== session, run: toggleTimer },
    notes: { icon: NotebookPen, text: "Notes", active: !!settings.statusNotes, run: popup("status-bar", "notes") },
    dark: { icon: Eclipse, text: dark ? "Dark on" : "Dark off", active: dark, disabled: !host || !rules, run: () => client.updateSiteControl(host, { darkEnabled: !dark }) },
    version: { icon: Info, text: (update?.current ?? status?.version ?? "—") + (update?.available ? " · Update " + update.available : ""), active: !!update?.available, run: () => client.checkForUpdate() },
    scroll: { icon: ArrowDownUp, text: scroll == null ? "—" : scroll + "%", active: !!scroll, disabled: !tab, run: () => tab && client.pageScroll(tab.id, true) },
    top: { icon: ArrowUp, text: "Top", active: !!scroll, disabled: !tab, run: () => tab && client.pageScroll(tab.id, true) },
  };
  return controls;
}
