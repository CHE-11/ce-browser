import { useEffect, useRef } from "react";
import { ToolbarIcon } from "@/built_in_extensions";
import { builtinTool } from "@/built_in_extensions/builtin";
import { tabParams } from "@/built_in_extensions/shared";
import {
  collapseSidePanel, openExtensionPanel, openHostPopout, openPopup, showNotice,
  toggleAgentPanel, toggleAutomationPanel, toggleConsolePanel, toggleHostPanel,
  toggleScriptingPanel, toggleShoppingPanel,
} from "@/lib/browser-client";
import { extensionOpenAs } from "@/lib/extension-open";
import { builtinToolEnabled } from "@/lib/toolbar-pin";
import type { BrowserSettings, ExtensionInfo, HostExtensionInfo, SidePanelInfo, TabInfo } from "@type/browser";

type Props = {
  action: { id: string };
  extensions: ExtensionInfo[];
  hosts: HostExtensionInfo[];
  settings: BrowserSettings | null;
  panels: SidePanelInfo[];
  activeTab: TabInfo | undefined;
  pinned: boolean;
};

const panelTools = new Map([
  ["agent", toggleAgentPanel],
  ["automations", toggleAutomationPanel],
  ["console", toggleConsolePanel],
  ["scripting", toggleScriptingPanel],
  ["shopping", toggleShoppingPanel],
]);

export function ExtensionMenuAction({ action, extensions, hosts, settings, panels, activeTab, pinned }: Props) {
  const handled = useRef<Props["action"] | null>(null);
  const fallback = !pinned && builtinTool(action.id) && builtinToolEnabled(settings, action.id)
    && !panelTools.has(action.id) && action.id !== "translate";
  const slot = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    const anchor = document.getElementById("address-extensions-page");
    if (!anchor || handled.current === action) return;
    handled.current = action;
    const { id } = action;
    const openPanel = (extensionId: string, toggle: (id: string) => Promise<boolean>) => {
      const panel = panels.find((item) => item.extensionId === extensionId);
      if (!panel) void toggle(extensionId);
      else if (panel.collapsed) void collapseSidePanel(panel.id, false);
    };
    const extension = extensions.find((item) => item.id === id);
    if (extension) {
      if (extension.popup && extensionOpenAs(settings, id) !== "panel") {
        void openPopup("extension", anchor, { params: `id=${id}` });
      } else if (extension.sidePanel || extension.popup) {
        openPanel(id, openExtensionPanel);
      }
      return;
    }
    const host = hosts.find((item) => item.enabled && `host:${item.id}` === id);
    if (host) {
      if (host.surfaces.popup) void openPopup("host", anchor, { params: `id=${host.id}` });
      else if (host.surfaces.panel) openPanel(host.id, toggleHostPanel);
      else if (host.surfaces.popout) void openHostPopout(host.id);
      return;
    }
    if (!builtinTool(id) || !builtinToolEnabled(settings, id)) return;
    const panel = panelTools.get(id);
    if (panel) {
      void panel(true);
      return;
    }
    if (id === "translate" && activeTab) {
      void openPopup("translate", anchor, { params: tabParams(activeTab) });
      return;
    }

    // Keep the tool's own tab checks, popup parameters and action listeners.
    const entry = document.getElementById(`address-tool-${id}`)
      ?? document.getElementById(`address-field-tool-${id}`)
      ?? document.getElementById(`tools-tool-${id}`);
    const target = entry ?? slot.current;
    const button = target?.querySelector<HTMLButtonElement>("button.chrome-toolbar-button");
    if (!target || !button || button.disabled) {
      void showNotice("This tool is unavailable on the current page.");
      return;
    }
    target.dataset.overflowAnchor = anchor.closest<HTMLElement>("[data-overflow-anchor]")?.dataset.overflowAnchor ?? anchor.id;
    try {
      button.click();
    } finally {
      delete target.dataset.overflowAnchor;
    }
  }, [action, extensions, hosts, settings, panels, activeTab]);

  return fallback ? (
    <span id="extension-menu-tool" hidden ref={slot}>
      <ToolbarIcon key={action.id} id={action.id} activeTab={activeTab} settings={settings} />
    </span>
  ) : null;
}
