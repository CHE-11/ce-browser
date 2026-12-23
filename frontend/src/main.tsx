import "./lib/console-capture";
import { lazy, Profiler, StrictMode, Suspense } from "react";
import { startPerformanceTracking, recordCommit, traceStartup } from "./lib/performance";
import { createRoot } from "react-dom/client";
import { applyAppearance, applyFont, noteWindowsScheme, readAppearance, readFont } from "./lib/appearance";
import { getUserStyles, getWindowsColorScheme, onUserStylesChanged, onWindowsColorScheme } from "./lib/browser-client";
import { useGuestMode } from "./lib/useGuestMode";
import { useRoute } from "./lib/route";
import { applyUserStyles } from "./lib/user-styles";
import { applyZoom, readZoom } from "./lib/zoom";
import { PanelSurface } from "./components/PanelDock";
import { BrowserPage } from "./features/Browser/Browser.page";
import "./index.css";

const DatasetsPage = lazy(() => import("./features/Datasets/Datasets.page").then((module) => ({ default: module.DatasetsPage })));
const CaptureEditorPage = lazy(() => import("./built_in_extensions/capture-editor/CaptureEditor.page").then((module) => ({ default: module.CaptureEditorPage })));
const DownloadsPage = lazy(() => import("./features/Downloads/Downloads.page").then((module) => ({ default: module.DownloadsPage })));
const FilesPage = lazy(() => import("./built_in_extensions/files/Files.page").then((module) => ({ default: module.FilesPage })));
const NetworkPage = lazy(() => import("./built_in_extensions/network/Network.page").then((module) => ({ default: module.NetworkPage })));
const ExtensionsPage = lazy(() => import("./features/Extensions/Extensions.page").then((module) => ({ default: module.ExtensionsPage })));
const PeekPage = lazy(() => import("./features/Peek/Peek.page").then((module) => ({ default: module.PeekPage })));
const PermissionsPage = lazy(() => import("./features/Permissions/Permissions.page").then((module) => ({ default: module.PermissionsPage })));
const PopupPage = lazy(() => import("./features/Popup/Popup.page").then((module) => ({ default: module.PopupPage })));
const PrintEditorPage = lazy(() => import("./built_in_extensions/print-to-pdf/PrintEditor.page").then((module) => ({ default: module.PrintEditorPage })));
const ReaderPage = lazy(() => import("./built_in_extensions/reader/Reader.page").then((module) => ({ default: module.ReaderPage })));
const ScriptsPage = lazy(() => import("./built_in_extensions/scripting/Scripts.page").then((module) => ({ default: module.ScriptsPage })));
const ScriptingPanelPage = lazy(() => import("./built_in_extensions/scripting/ScriptingPanel.page").then((module) => ({ default: module.ScriptingPanelPage })));
const RewritesPage = lazy(() => import("./built_in_extensions/rewrites/Rewrites.page").then((module) => ({ default: module.RewritesPage })));
const ShortcutsPage = lazy(() => import("./features/Shortcuts/Shortcuts.page").then((module) => ({ default: module.ShortcutsPage })));
const StoragePage = lazy(() => import("./features/Storage/Storage.page").then((module) => ({ default: module.StoragePage })));
const SettingsPage = lazy(() => import("./features/Settings/Settings.page").then((module) => ({ default: module.SettingsPage })));
const StylesPage = lazy(() => import("./features/Styles/Styles.page").then((module) => ({ default: module.StylesPage })));
const ShoppingPage = lazy(() => import("./built_in_extensions/shopping/Shopping.page").then((module) => ({ default: module.ShoppingPage })));
const ShoppingPanelPage = lazy(() => import("./built_in_extensions/shopping/ShoppingPanel.page").then((module) => ({ default: module.ShoppingPanelPage })));
const WhatsNewPage = lazy(() => import("./features/WhatsNew/WhatsNew.page").then((module) => ({ default: module.WhatsNewPage })));
const BookmarksPage = lazy(() => import("./features/Bookmarks/Bookmarks.page").then((module) => ({ default: module.BookmarksPage })));
const BoardsPage = lazy(() => import("./built_in_extensions/boards/page/Boards.page").then((module) => ({ default: module.BoardsPage })));
const HistoryPage = lazy(() => import("./features/History/History.page").then((module) => ({ default: module.HistoryPage })));

// Vite can re-evaluate this entry after an edit. A webview owns one root,
// one set of performance observers and one set of appearance listeners.
const existingRoot = import.meta.hot?.data.reactRoot as ReturnType<typeof createRoot> | undefined;
if (!existingRoot) {
  if (import.meta.env.DEV || traceStartup) startPerformanceTracking();
  const appearance = readAppearance();
  applyAppearance(appearance.theme, appearance.colorMode);
  applyFont(readFont());
  applyZoom(readZoom());

  void getWindowsColorScheme()
    .then((scheme) => noteWindowsScheme(scheme))
    .catch(() => undefined);
  void onWindowsColorScheme((scheme) => noteWindowsScheme(scheme));

  void getUserStyles()
    .then((styles) => applyUserStyles(styles.css))
    .catch(() => undefined);
  void onUserStylesChanged((styles) => applyUserStyles(styles.css));
}

const GuestBrowser = lazy(() => import("./features/Guest/Guest.page").then(m => ({ default: m.GuestPage })));
const GuestStart = lazy(() => import("./features/Guest/GuestStart.page").then(m => ({ default: m.GuestStartPage })));

function App() {
  const route = useRoute();
  const guest = useGuestMode();
  if (guest === null) return null;
  if (guest) {
    if (route.kind === "browser") return <GuestBrowser />;
    if (route.kind === "popup" && (route.popup === "host" || route.popup === "toast")) {
      return <PopupPage popup={route.popup} params={route.params} guest />;
    }
    if (route.kind === "page" && route.page === "downloads") return <DownloadsPage guest />;
    return <GuestStart />;
  }
  if (route.kind === "browser") {
    return <BrowserPage />;
  }
  if (route.kind === "popup") {
    return <PopupPage popup={route.popup} params={route.params} />;
  }
  switch (route.page) {
    case "bookmarks":
      return <BookmarksPage />;
    case "downloads":
      return <DownloadsPage />;
    case "files":
      return <FilesPage params={route.params} />;
    case "history":
      return <HistoryPage />;
    case "network":
      return <NetworkPage tabId={Number(route.params.get("id"))} />;
    case "settings":
      return <SettingsPage />;
    case "styles":
      return <StylesPage />;
    case "shopping":
      return <ShoppingPage params={route.params} />;
    case "shopping-panel":
      return (
        <PanelSurface>
          <ShoppingPanelPage />
        </PanelSurface>
      );
    case "extensions":
      return <ExtensionsPage />;
    case "print-editor":
      return <PrintEditorPage params={route.params} />;
    case "peek":
      return <PeekPage />;
    case "reader":
      return <ReaderPage />;
    case "permissions":
      return <PermissionsPage />;
    case "scripts":
      return <ScriptsPage params={route.params} />;
    case "shortcuts":
      return <ShortcutsPage />;
    case "rewrites":
      return <RewritesPage />;
    case "storage":
      return <StoragePage params={route.params} />;
    case "capture-editor":
      return <CaptureEditorPage />;
    case "boards":
      return <BoardsPage params={route.params} />;
    case "whats-new":
      return <WhatsNewPage params={route.params} />;
    case "scripting-panel":
      return (
        <PanelSurface>
          <ScriptingPanelPage />
        </PanelSurface>
      );
    case "datasets":
      return <DatasetsPage params={route.params} />;
    default:
      return <BookmarksPage />;
  }
}

const root = document.getElementById("root");
if (!root) {
  throw new Error("Root element is missing");
}

// A website could frame the app origin to reach the browser commands. Framed copies render nothing.
if (window.top === window.self) {
  const reactRoot = existingRoot ?? createRoot(root);
  if (import.meta.hot) import.meta.hot.data.reactRoot = reactRoot;
  reactRoot.render(
    <StrictMode>
      <Suspense fallback={<div id="route-loading" className="size-full" aria-busy="true" />}>
        {import.meta.env.DEV ? <Profiler id="app" onRender={recordCommit}><App /></Profiler> : <App />}
      </Suspense>
    </StrictMode>,
  );
}
