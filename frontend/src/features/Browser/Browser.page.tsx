import { recordCommit, sampleRestoreFrames, traceStartup } from "@/lib/performance";
import { saveBuiltinToolbarState } from "@/built_in_extensions/toolbar-state";
import { backdropSupport, clearFind, onBrowserCommand, openPopup, setUiInsets } from "@/lib/browser-client";
import { leaveTab } from "@/lib/tab-hover";
import { hostToolbarIds, splitToolbar } from "@/lib/toolbar-pin";
import { toolbarSide } from "@/lib/toolbar-side";
import { useTabs, useBookmarks, useDownloads, useHistory, useExtensions, useHostExtensions, useAppearanceState } from "@/lib/use-browser";
import { useCallback, useRef, useState, useEffect, useLayoutEffect } from "react";
import { bottomInset, insetKey, readToolbarHeight, rememberToolbarHeight } from "@/lib/browser-insets";
import type { PopupKind } from "@type/browser";
import { BrowserBody } from "./BrowserBody";
import { BrowserHeader } from "./BrowserHeader";
import { StatusBar } from "./StatusBar";
import { ExtensionsToolbar } from "../Extensions/ExtensionsToolbar";
import { openTabOverview } from "../Tabs/TabOverview";


export function BrowserPage() {
  useLayoutEffect(() => { if (traceStartup && !import.meta.env.DEV) recordCommit(); });
  const snapshot = useTabs();
  const restoring = snapshot.windowTabs.some(tab => !tab.loaded);
  useEffect(() => restoring ? sampleRestoreFrames() : undefined, [restoring]);
  const bookmarks = useBookmarks();
  const downloads = useDownloads();
  const history = useHistory();
  const { extensions, loaded: extensionsLoaded } = useExtensions();
  const { extensions: hostExtensions, loaded: hostsLoaded } = useHostExtensions();
  const { settings, loaded: settingsLoaded } = useAppearanceState();
  const [initialToolbarHeight] = useState(readToolbarHeight);
  const toolbarReady = settingsLoaded && extensionsLoaded && hostsLoaded;
  const headerRef = useRef<HTMLDivElement>(null);
  const sidebarRef = useRef<HTMLElement>(null);
  const toolbarRef = useRef<HTMLElement>(null);
  const statusRef = useRef<HTMLElement>(null);
  const [findTab, setFindTab] = useState<number | null>(null);
  const [findToken, setFindToken] = useState(0);
  const [findAllToken, setFindAllToken] = useState(0);
  const [findPanel, setFindPanel] = useState(false);
  const findTabRef = useRef<number | null>(null);
  const activeIdRef = useRef<number | undefined>(undefined);
  const toolbarRecorded = useRef(false);

  const activeTab = snapshot.tabs.find((tab) => tab.id === snapshot.activeId);
  const vertical = settings?.tabLayout === "vertical";
  const hoverPreview = settings?.tabHoverPreview;
  const toolExtensionIds = [
    ...extensions.filter((extension) => extension.enabled).map((extension) => extension.id),
    ...hostToolbarIds(hostExtensions),
  ];
  const toolSplit = splitToolbar(settings, toolExtensionIds);
  const toolSide = toolbarSide(settings);
  const showTools = !snapshot.fullscreen && settings?.showToolsToolbar !== false && toolSplit.tools.length > 0;
  const showToolStrip = showTools && (toolSide === "left" || toolSide === "right");
  const showTopToolbar = showTools && toolSide === "top";
  const split = snapshot.split;
  const splitShown =
    !!split && !snapshot.fullscreen && (snapshot.activeId === split.left || snapshot.activeId === split.right);

  useEffect(() => {
    document.title = activeTab ? `${activeTab.title || activeTab.url} - ce-browser` : "ce-browser";
  }, [activeTab]);

  useEffect(() => {
    if (!settings || toolbarRecorded.current) {
      return;
    }
    toolbarRecorded.current = true;
    void saveBuiltinToolbarState().catch((error: unknown) => {
      console.error(error);
    });
  }, [settings]);

  const backdrop = settings?.windowBackdrop && settings.windowBackdrop !== "none" ? settings.windowBackdrop : null;
  useEffect(() => {
    const root = document.documentElement;
    if (!backdrop) {
      delete root.dataset.backdrop;
      return;
    }
    let cancelled = false;
    void backdropSupport()
      .then((support) => {
        if (cancelled) {
          return;
        }
        const drawn = !support.restartNeeded && (backdrop === "mica" ? support.mica : support.acrylic);
        if (drawn) {
          root.dataset.backdrop = backdrop;
          document.getElementById("ce-page-background")?.remove();
        } else {
          delete root.dataset.backdrop;
        }
      })
      .catch(() => delete root.dataset.backdrop);
    return () => {
      cancelled = true;
    };
  }, [backdrop]);

  useEffect(() => {
    if (hoverPreview === false) {
      leaveTab(true);
    }
  }, [hoverPreview]);

  activeIdRef.current = activeTab?.id;
  findTabRef.current = findTab;
  const findShown = findTab !== null && activeTab?.id === findTab;

  useEffect(() => {
    if (findTab === null) {
      setFindPanel(false);
    }
  }, [findTab]);

  useEffect(() => {
    if (findTab !== null && !snapshot.tabs.some((tab) => tab.id === findTab)) {
      setFindTab(null);
    }
  }, [snapshot.tabs, findTab]);

  const toggleFind = useCallback(() => {
    const current = activeIdRef.current;
    if (current === undefined) return;
    const openOn = findTabRef.current;
    if (openOn !== null) void clearFind(openOn);
    if (openOn === current) {
      setFindTab(null);
      return;
    }
    setFindTab(current);
    setFindToken((token) => token + 1);
  }, []);

  useEffect(() => {
    /** Centred across the window, `top` px down. */
    const centered = (kind: PopupKind, top: number, params = "") =>
      void openPopup(kind, { x: 0, y: 0, width: window.innerWidth, height: top - 4 }, { params, placement: "bottom-center" });
    const unlisten = onBrowserCommand((command) => {
      switch (command) {
        case "find":
          toggleFind();
          break;
        case "find-all": {
          const current = activeIdRef.current;
          if (current === undefined) {
            break;
          }
          const openOn = findTabRef.current;
          if (openOn !== null && openOn !== current) {
            void clearFind(openOn);
          }
          setFindTab(current);
          setFindToken((token) => token + 1);
          setFindAllToken((token) => token + 1);
          break;
        }
        case "palette":
          centered("command-palette", 52);
          break;
        case "tab-search":
          centered("tab-search", 52);
          break;
        case "shortcut-sheet":
          centered("shortcut-sheet", 52);
          break;
        case "tab-switcher":
        case "tab-switcher-back":
          centered("tab-switcher", Math.max(52, window.innerHeight / 2 - 220), `step=${command === "tab-switcher" ? 1 : -1}`);
          break;
        case "tab-overview":
          void openTabOverview(true);
          break;
      }
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [toggleFind]);

  const reportedInsets = useRef("");
  const lastToolbarHeight = useRef(initialToolbarHeight);
  useLayoutEffect(() => {
    const header = headerRef.current;
    if (!header) {
      return;
    }
    const report = () => {
      const height = header.getBoundingClientRect().height;
      const top = Math.ceil(height);
      // Pages are placed on the next whole pixel. This starts the strip beside them there too.
      const browser = header.closest("#browser");
      const sidebar = sidebarRef.current ? Math.ceil(sidebarRef.current.getBoundingClientRect().width) : 0;
      const toolBox = toolbarRef.current?.getBoundingClientRect();
      const toolWidth = toolBox ? Math.ceil(toolBox.width) : 0;
      const toolHeight = toolBox ? Math.ceil(toolBox.height) : 0;
      const results = document.getElementById("find-results");
      const resultsWidth = results ? Math.ceil(results.getBoundingClientRect().width) : 0;
      const left = sidebar + (toolSide === "left" ? toolWidth : 0);
      const right = (toolSide === "right" ? toolWidth : 0) + resultsWidth;
      const bottom = bottomInset(
        statusRef.current?.getBoundingClientRect().height ?? 0,
        toolSide === "bottom" ? toolBox?.height ?? 0 : 0,
      );
      if (toolbarReady && settings && !snapshot.fullscreen) {
        const height = showTopToolbar ? toolHeight : 0;
        if (height !== lastToolbarHeight.current && (!showTopToolbar || height > 0)) {
          lastToolbarHeight.current = height;
          rememberToolbarHeight(height);
        }
      }
      const key = insetKey(top, left, right, bottom);
      if (!key) return;
      const slack = `${top - height}px`;
      if (browser instanceof HTMLElement && browser.style.getPropertyValue("--chrome-top-slack") !== slack) {
        browser.style.setProperty("--chrome-top-slack", slack);
      }
      if (reportedInsets.current === key) return;
      reportedInsets.current = key;
      void setUiInsets(top, left, right, bottom).catch(() => {
        if (reportedInsets.current === key) reportedInsets.current = "";
      });
    };
    report();
    let frame = 0;
    const observer = new ResizeObserver(() => {
      if (frame) return;
      frame = requestAnimationFrame(() => {
        frame = 0;
        report();
      });
    });
    observer.observe(header);
    if (sidebarRef.current) {
      observer.observe(sidebarRef.current);
    }
    if (toolbarRef.current) {
      observer.observe(toolbarRef.current);
    }
    if (statusRef.current) observer.observe(statusRef.current);
    const results = document.getElementById("find-results");
    if (results) {
      observer.observe(results);
    }
    return () => {
      observer.disconnect();
      cancelAnimationFrame(frame);
    };
  }, [vertical, snapshot.fullscreen, showTools, showTopToolbar, toolbarReady, toolSide, settings, findPanel, findShown]);

  const showBookmarksBar = settings?.showBookmarksBar ?? true;

  return (
    <div id="browser" className="flex h-full flex-col bg-zinc-950 text-zinc-100">
      <BrowserHeader
        headerRef={headerRef}
        snapshot={snapshot}
        vertical={vertical}
        bookmarks={bookmarks}
        downloads={downloads}
        history={history}
        extensions={extensions}
        settings={settings}
        showBookmarksBar={showBookmarksBar}
        showToolsToolbar={showTopToolbar}
        pendingToolbarHeight={toolbarReady || snapshot.fullscreen ? 0 : initialToolbarHeight}
        toolbarRef={toolSide === "top" ? toolbarRef : undefined}
        findTab={findTab}
        findToken={findToken}
        findAllToken={findAllToken}
        findPanel={findPanel}
        onFindPanelChange={setFindPanel}
        activeTab={activeTab}
        onCloseFind={() => setFindTab(null)}
      />
      <BrowserBody
        snapshot={snapshot}
        settings={settings}
        vertical={vertical}
        sidebarRef={sidebarRef}
        toolbarRef={toolbarRef}
        activeTab={activeTab}
        split={split}
        splitShown={splitShown}
        showToolStrip={showToolStrip}
        toolSide={toolSide}
        extensions={extensions}
      />
      {showTools && toolSide === "bottom" ? (
        <ExtensionsToolbar ref={toolbarRef} side="bottom" activeTab={activeTab} extensions={extensions} settings={settings} />
      ) : null}
      {settings?.showStatusBar && !snapshot.fullscreen ? (
        <StatusBar barRef={statusRef} activeTab={activeTab} settings={settings} onFind={toggleFind} />
      ) : null}
    </div>
  );
}
