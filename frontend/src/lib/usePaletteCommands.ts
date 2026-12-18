import { useMemo, type RefObject } from "react";
import {
  activateTab,
  clearSiteCache,
  debugToggleHud,
  createEphemeralTab,
  createTab,
  groupBySite,
  navigate,
  openDevtools,
  openExtensionPanel,
  openPopup,
  openReader,
  restoreClosed,
  saveSettings,
  sendUiCommand,
  sleepOtherTabs,
  startFlowRecording,
  toggleAgentPanel,
  toggleAutomationPanel,
  toggleScriptingPanel,
  toggleConsolePanel,
  toggleShoppingPanel,
  switchWorkspace,
  zoomTab,
} from "@/lib/browser-client";
import { extensionOpenAs } from "@/lib/extension-open";
import { useRecentlyClosed, type WindowTabsState } from "@/lib/use-browser";
import { BUILTIN_TOOLS } from "@/built_in_extensions/builtin";
import { builtinToolEnabled } from "@/lib/toolbar-pin";
import { siteKey } from "@/built_in_extensions/page-controls/site";
import { toggleSystemColorScheme } from "@/built_in_extensions/light-dark/toggle";
import { tabParams } from "@/built_in_extensions/shared";
import { waybackUrl } from "@/built_in_extensions/wayback/WaybackButton";
import { SETTINGS_INDEX } from "@features/Settings/settings-index";
import { SETTINGS_SECTIONS } from "@/features/Settings/settings-sections";
import type { ClosedEntry, BrowserSettings, ExtensionInfo, PopupKind, TabInfo } from "@type/browser";
import type { Hit } from "@/types/Palette";

function closedLabel(entry: ClosedEntry) {
  if (entry.kind === "group") {
    return `Reopen group ${entry.group?.name.trim() || "without a name"} (${entry.tabs.length} tabs)`;
  }
  if (entry.kind === "batch") {
    return `Reopen ${entry.tabs.length} tabs`;
  }
  return `Reopen ${entry.tabs[0]?.title || entry.tabs[0]?.url || "tab"}`;
}

/** Tools whose action opens a popup over the palette. The rest run and the palette closes. */
function toolReplacesPalette(id: string, hasTab: boolean) {
  switch (id) {
    case "debug-hud":
    case "rewrites":
    case "clear-cache":
    case "wayback":
    case "light-dark":
    case "shopping":
      return false;
    case "font-picker":
    case "theme-picker":
    case "style-picker":
    case "network-speed":
    case "rewrite":
      return true;
    default:
      return hasTab;
  }
}

/** Opens a ce://settings row, reusing an open settings tab. */
async function openSetting(tabs: TabInfo[], id: string) {
  const url = `ce://settings?focus=${encodeURIComponent(id)}`;
  const open = tabs.find((tab) => tab.url.startsWith("ce://settings"));
  if (open) {
    await activateTab(open.id);
    return navigate(open.id, url);
  }
  return createTab(url);
}

export function usePaletteCommands(
  snapshot: WindowTabsState,
  settings: BrowserSettings | null,
  extensions: ExtensionInfo[],
  anchor?: RefObject<HTMLElement | null>,
) {
  const closed = useRecentlyClosed();
  const active = snapshot.tabs.find((tab) => tab.id === snapshot.activeId);

  return useMemo<Hit[]>(() => {
    const openHere = (kind: PopupKind, params: string) =>
      openPopup(kind, anchor?.current ?? { x: 0, y: 0 }, { params });

    const actions: Hit[] = [
      { id: "new-tab", title: "New tab", hint: "Ctrl+T", group: "Action", run: () => createTab() },
      { id: "ephemeral", title: "New ephemeral tab", hint: "InPrivate", group: "Action", run: () => createEphemeralTab() },
      { id: "tab-search", title: "Search tabs", hint: "Ctrl+Shift+A", group: "Action", replacesPopup: true, run: () => sendUiCommand("tab-search") },
      { id: "shortcut-sheet", title: "Keyboard shortcut cheat sheet", hint: "Ctrl+/", group: "Action", replacesPopup: true, run: () => sendUiCommand("shortcut-sheet") },
      { id: "group-by-site", title: "Group tabs by site", hint: "Tab groups", group: "Action", run: () => groupBySite() },
      { id: "bookmarks", title: "Bookmarks", hint: "ce://bookmarks", group: "Action", run: () => createTab("ce://bookmarks") },
      { id: "boards", title: "Boards", hint: "ce://boards", group: "Action", run: () => createTab("ce://boards") },
      { id: "downloads", title: "Downloads", hint: "ce://downloads", group: "Action", run: () => createTab("ce://downloads") },
      { id: "files", title: "Files", hint: "ce://files", group: "Action", run: () => createTab("ce://files") },
      { id: "history", title: "History", hint: "ce://history", group: "Action", run: () => createTab("ce://history") },
      { id: "settings", title: "Settings", hint: "ce://settings", group: "Action", run: () => openSetting(snapshot.windowTabs, "settings-profiles") },
      { id: "styles", title: "Styles", hint: "ce://styles", group: "Action", run: () => createTab("ce://styles") },
      { id: "extensions", title: "Extensions", hint: "ce://extensions", group: "Action", run: () => createTab("ce://extensions") },
      { id: "scripts", title: "Scripts", hint: "ce://scripts", group: "Action", keywords: "scripting css javascript typescript python", run: () => createTab("ce://scripts") },
      { id: "permissions", title: "Permissions", hint: "ce://permissions", group: "Action", run: () => createTab("ce://permissions") },
      { id: "shortcuts", title: "Keyboard shortcuts", hint: "ce://shortcuts", group: "Action", run: () => createTab("ce://shortcuts") },
      { id: "rewrites", title: "Request rules", hint: "ce://rewrites", group: "Action", run: () => createTab("ce://rewrites") },
      { id: "storage", title: "Site storage", hint: "ce://storage", group: "Action", run: () => createTab("ce://storage") },
      { id: "find", title: "Find in page", hint: "Ctrl+F", group: "Action", run: () => sendUiCommand("find") },
      { id: "find-all", title: "Find in all tabs", hint: "Ctrl+Shift+F", group: "Action", run: () => sendUiCommand("find-all") },
      { id: "agent", title: "Agent", hint: "ce://agent", group: "Action", keywords: "ai chat automate browser task", run: () => createTab("ce://agent") },
      { id: "agent-panel", title: "Agent panel", hint: "Ctrl+Shift+Y", group: "Action", keywords: "ai automate browser task sidebar", run: () => toggleAgentPanel(true) },
      { id: "automations-panel", title: "Automations panel", hint: "Beside the page", group: "Action", keywords: "flows record macros", run: () => toggleAutomationPanel(true) },
      { id: "scripting-panel", title: "Scripting", hint: "Beside the page", group: "Action", keywords: "javascript typescript python css console editor", run: () => toggleScriptingPanel(true) },
      { id: "console-panel", title: "Console", hint: "Ctrl+Shift+J", group: "Action", keywords: "javascript repl devtools evaluate log", run: () => toggleConsolePanel(true) },
      { id: "shopping-panel", title: "Shopping panel", hint: "Beside the page", group: "Action", keywords: "prices coupons deals track", run: () => toggleShoppingPanel(true) },
      { id: "automations", title: "Automations", hint: "ce://automations", group: "Action", keywords: "flows macros schedule datasets rpa", run: () => createTab("ce://automations") },
      {
        id: "vertical",
        title: settings?.tabLayout === "vertical" ? "Horizontal tabs" : "Vertical tabs",
        hint: "Tab layout",
        group: "Action",
        run: async () => {
          if (settings) {
            await saveSettings({ ...settings, tabLayout: settings.tabLayout === "vertical" ? "horizontal" : "vertical" });
          }
        },
      },
    ];
    if (active) {
      actions.push(
        { id: "reader", title: "Reader mode", hint: "This page", group: "Action", run: () => openReader(active.id) },
        { id: "devtools", title: "Developer tools", hint: "F12", group: "Action", run: () => openDevtools(active.id) },
        { id: "zoom-in", title: "Zoom in", hint: "Ctrl++", group: "Action", run: () => zoomTab(active.id, "in") },
        { id: "zoom-out", title: "Zoom out", hint: "Ctrl+-", group: "Action", run: () => zoomTab(active.id, "out") },
        { id: "zoom-reset", title: "Reset zoom", hint: "Ctrl+0", group: "Action", run: () => zoomTab(active.id, "reset") },
        { id: "sleep-others", title: "Sleep other tabs", hint: "Free memory", group: "Action", keywords: "suspend", run: () => sleepOtherTabs(active.id) },
        { id: "record-flow", title: "Record a flow", hint: "Opens beside the page", group: "Action", keywords: "macro automation rpa", run: () => startFlowRecording(active.id) },
      );
    }
    const tabs: Hit[] = snapshot.windowTabs.map((tab) => {
      const workspace = tab.workspace !== snapshot.workspace ? snapshot.workspaces.find((item) => item.id === tab.workspace)?.name : undefined;
      return {
        id: `tab-${tab.id}`,
        title: tab.title || tab.url,
        hint: workspace ? `Tab in ${workspace}` : "Switch to tab",
        keywords: tab.url,
        iconUrl: tab.url,
        iconSrc: tab.favicon,
        group: "Tab",
        run: () => activateTab(tab.id),
      };
    });
    const reopen: Hit[] = (closed ?? []).slice(0, 10).map((entry) => ({
      id: `closed-${entry.id}`,
      title: closedLabel(entry),
      hint: "Recently closed",
      keywords: entry.tabs.map((tab) => `${tab.title} ${tab.url}`).join(" "),
      group: "Recently closed",
      run: () => restoreClosed(entry.id),
    }));
    const workspaces: Hit[] =
      settings?.workspacesEnabled === false
        ? []
        : snapshot.workspaces
            .filter((workspace) => workspace.id !== snapshot.workspace)
            .map((workspace) => ({
              id: `workspace-${workspace.id}`,
              title: `Switch to ${workspace.name}`,
              hint: "Workspace",
              group: "Workspace" as const,
              run: () => switchWorkspace(workspace.id),
            }));
    const sectionTitle = (id: string) => SETTINGS_SECTIONS.find((section) => section.id === id)?.title ?? "Settings";
    const settingsHits: Hit[] = SETTINGS_INDEX.map((entry) => ({
      id: `setting-${entry.id}`,
      title: entry.label,
      hint: `Settings, ${sectionTitle(entry.section)}`,
      keywords: entry.keywords,
      group: "Setting",
      run: () => openSetting(snapshot.windowTabs, entry.id),
    }));
    const tools: Hit[] = BUILTIN_TOOLS.filter((tool) => builtinToolEnabled(settings, tool.id) && (active || tool.dev || tool.anywhere)).map((tool) => ({
      id: `tool-${tool.id}`,
      title: tool.name,
      hint: tool.description,
      group: "Tool" as const,
      replacesPopup: toolReplacesPalette(tool.id, !!active),
      run: () => {
        if (tool.id === "debug-hud") {
          return debugToggleHud();
        }
        if (tool.id === "light-dark") {
          return toggleSystemColorScheme();
        }
        if (tool.id === "rewrites") {
          return createTab("ce://rewrites");
        }
        if (tool.id === "rewrite") {
          return openHere(tool.id, active ? tabParams(active) : "");
        }
        if (
          tool.id === "font-picker" ||
          tool.id === "theme-picker" ||
          tool.id === "style-picker" ||
          tool.id === "network-speed"
        ) {
          return openHere(tool.id, "");
        }
        if (!active) {
          return;
        }
        if (tool.id === "clear-cache") {
          return clearSiteCache(active.id);
        }
        if (tool.id === "wayback") {
          const archiveUrl = waybackUrl(active.url);
          return archiveUrl ? createTab(archiveUrl) : undefined;
        }
        if (tool.id === "network") {
          return openHere("network", `id=${active.id}`);
        }
        if (tool.id === "shopping") {
          return toggleShoppingPanel(true);
        }
        const params =
          tool.id === "page-controls" ? `${tabParams(active)}&host=${encodeURIComponent(siteKey(active.url))}` : tabParams(active);
        return openHere(tool.id as PopupKind, params);
      },
    }));
    const extensionHits: Hit[] = extensions
      .filter((extension) => extension.enabled && (extension.popup || extension.sidePanel))
      .map((extension) => {
        const asPanel = (!extension.popup && !!extension.sidePanel) || extensionOpenAs(settings, extension.id) === "panel";
        return {
          id: `extension-${extension.id}`,
          title: extension.defaultTitle || extension.name,
          hint: "Extension",
          keywords: extension.description,
          group: "Extension" as const,
          replacesPopup: !asPanel,
          run: () => (asPanel ? openExtensionPanel(extension.id) : openHere("extension", `id=${extension.id}`)),
        };
      });
    return [...actions, ...tabs, ...reopen, ...workspaces, ...settingsHits, ...tools, ...extensionHits];
  }, [active, anchor, closed, extensions, settings, snapshot.windowTabs, snapshot.workspace, snapshot.workspaces]);
}
