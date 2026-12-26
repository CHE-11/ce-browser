import { lazy, Suspense, useEffect, useMemo, useState } from "react";
import type { PopupShow } from "@type/browser";
import { AddressBarEllipsisMenu } from "@/features/AddressBar/AddressBarEllipsisMenu";
import { AddressOverflowMenu } from "@/features/AddressBar/AddressOverflowMenu";
import { HttpConfirm } from "@/features/AddressBar/HttpConfirm";
import { AddressBarExtensionPopover } from "@/features/AddressBar/AddressBarExtensionPopover";
import { PopupFrame } from "@/components/PopupFrame";
import { StatusPopover } from "@/components/StatusPopover";
import { StatusBarContextMenu } from "../Browser/StatusBarContextMenu";
import { ClosingDialog } from "../Browser/ClosingDialog";
import { Toast } from "@/components/Toast";
import { onPopupHide, onPopupShow, popupCurrent } from "@lib/browser-client";
import { PopupHostContext, type PopupHostState } from "@lib/popup-host";
import { useAppearanceState, useBookmarksState, useExtensions, useTabs } from "@lib/use-browser";
import { AddressBarDropdownMenu } from "@/features/AddressBar/AddressBarDropdownMenu";
import { ProfileSwitcher } from "@/features/AddressBar/ProfileSwitcher";
import { FontPicker } from "@/built_in_extensions/font-picker/FontPicker";
import { StylePicker } from "@/built_in_extensions/style-picker/StylePicker";
import { ThemePicker } from "@/built_in_extensions/theme-picker/ThemePicker";
import { AddressBarExtensionPinContextMenu } from "@/features/AddressBar/AddressBarExtensionPinContextMenu";
import { PinContextMenu } from "@/features/AddressBar/PinContextMenu";
import { BookmarkAdd } from "../Bookmarks/BookmarksBar/BookmarkAdd";
import { BookmarkEditor } from "../Bookmarks/BookmarksBar/BookmarkEditor";
import { BookmarkFolderMenu } from "../Bookmarks/BookmarksBar/BookmarkFolderMenu";
import { BookmarkRename } from "../Bookmarks/BookmarksBar/BookmarkRename";
import { BookmarksBarOverflow } from "../Bookmarks/BookmarksBar/BookmarksBarOverflow";
import { CommandPalette } from "../../built_in_extensions/command-palette/CommandPalette";
import { PageControlsPopover } from "../../built_in_extensions/page-controls/PageControlsPopover";
import { SavedPrompt } from "../../built_in_extensions/shopping/SavedPrompt";
import { DownloadsPopover } from "../Downloads/DownloadsPopover";
import { FindAllPopover } from "../FindAll/FindAllPopover";
import { HistoryPopover } from "../History/HistoryPopover";
import { UnresponsivePrompt } from "../PageRecovery/UnresponsivePrompt";
import { GuestMenu } from "../Guest/GuestMenu";
import { PermissionPrompt } from "../Permissions/PermissionPrompt";
import { ShortcutSheet } from "../Shortcuts/ShortcutSheet";
import { SiteInfoPanel } from "../SiteInfo/SiteInfoPanel";
import { TabContextMenu } from "../Tabs/TabContextMenu";
import { TabGroupFlyout } from "../Tabs/TabGroupFlyout";
import { TabGroupMenu } from "../Tabs/TabGroupMenu";
import { TabHoverCard } from "../Tabs/TabHoverCard";
import { TabOverview } from "../Tabs/TabOverview";
import { TabSearch } from "../Tabs/TabSearch";
import { TabSwitcher } from "../Tabs/TabSwitcher";
import { WorkspaceMenu } from "../Workspace/WorkspaceMenu";
import { BookmarkMenuTarget, BookmarksBarContextMenu } from "../Bookmarks/BookmarksBar/BookmarksBarContextMenu";


// Keep common menus synchronous in the reusable host. Load specialized
// extension panels only when requested, before reporting their measured size.
const AdBlockerPopover = lazy(() => import("../../built_in_extensions/ad-blocker/AdBlockerPopover").then((module) => ({ default: module.AdBlockerPopover })));
const ExtractPopover = lazy(() => import("../../built_in_extensions/extract/ExtractPopover").then((module) => ({ default: module.ExtractPopover })));
const BoardImagesPopover = lazy(() => import("../../built_in_extensions/boards/BoardImagesPopover").then((module) => ({ default: module.BoardImagesPopover })));
const BoardDropPopover = lazy(() => import("../../built_in_extensions/boards/popover/BoardDropPopover").then((module) => ({ default: module.BoardDropPopover })));
const BoardsPopover = lazy(() => import("../../built_in_extensions/boards/popover/BoardsPopover").then((module) => ({ default: module.BoardsPopover })));
const ClearSiteDataPopover = lazy(() => import("../../built_in_extensions/clear-site-data/ClearSiteDataPopover").then((module) => ({ default: module.ClearSiteDataPopover })));
const MediaGrid = lazy(() => import("../../built_in_extensions/media/MediaGrid").then((module) => ({ default: module.MediaGrid })));
const MediaHub = lazy(() => import("../../built_in_extensions/media/MediaHub").then((module) => ({ default: module.MediaHub })));
const NetworkPopover = lazy(() => import("../../built_in_extensions/network/NetworkPopover").then((module) => ({ default: module.NetworkPopover })));
const NetworkSpeedPopover = lazy(() => import("../../built_in_extensions/network-speed/NetworkSpeedPopover").then((module) => ({ default: module.NetworkSpeedPopover })));
const PageCapturePopover = lazy(() => import("../../built_in_extensions/page-capture/PageCapturePopover").then((module) => ({ default: module.PageCapturePopover })));
const PasswordPopover = lazy(() => import("../../built_in_extensions/password/Password").then((module) => ({ default: module.PasswordPopover })));
const PrintPdfPopover = lazy(() => import("../../built_in_extensions/print-to-pdf/PrintPdfPopover").then((module) => ({ default: module.PrintPdfPopover })));
const ReadingPopover = lazy(() => import("../../built_in_extensions/reading/Reading").then((module) => ({ default: module.ReadingPopover })));
const RewritePopover = lazy(() => import("../../built_in_extensions/rewrite/RewritePopover").then((module) => ({ default: module.RewritePopover })));
const SelectionTranslatePopover = lazy(() => import("../../built_in_extensions/translate/SelectionTranslate").then((module) => ({ default: module.SelectionTranslatePopover })));
const TranslatePopover = lazy(() => import("../../built_in_extensions/translate/Translate").then((module) => ({ default: module.TranslatePopover })));
const WebpageMarkdownPopover = lazy(() => import("../../built_in_extensions/webpage-markdown/WebpageMarkdownPopover").then((module) => ({ default: module.WebpageMarkdownPopover })));
const WhatRunsPopover = lazy(() => import("../../built_in_extensions/what-runs/WhatRunsPopover").then((module) => ({ default: module.WhatRunsPopover })));


type PopupPageProps = {
  popup: string;
  params: URLSearchParams;
};

/** `host` is a popup window that stays loaded and shows whatever it is sent. Toasts load
 * their own route. */
export function PopupPage({ guest, ...props }: PopupPageProps & { guest?: boolean }) {
  if (guest) return props.popup === "host" ? <PopupHost appearanceReady /> : <RoutedPopup {...props} />;
  if (props.popup === "closing") return <ClosingStandalone params={props.params} />;
  return <ProfilePopup {...props} />;
}

function ClosingStandalone({ params }: { params: URLSearchParams }) {
  useAppearanceState();
  return <RoutedPopup popup="closing" params={params} />;
}

function ProfilePopup({ popup, params }: PopupPageProps) {
  const { loaded } = useAppearanceState();
  useBookmarksState();
  useTabs();
  useExtensions();

  if (popup === "host") {
    return <PopupHost appearanceReady={loaded} />;
  }
  return <RoutedPopup key={`${popup}?${params.toString()}`} popup={popup} params={params} />;
}

function RoutedPopup({ popup, params }: PopupPageProps) {
  useEffect(() => {
    document.title = `ce-browser ${popup}`;
  }, [popup]);
  return <PopupContent popup={popup} params={params} />;
}

function PopupHost({ appearanceReady }: { appearanceReady: boolean }) {
  const [show, setShow] = useState<PopupShow | null>(null);

  useEffect(() => {
    let alive = true;
    const unlisteners = [onPopupShow((next) => setShow(next)), onPopupHide(() => setShow(null))];
    void popupCurrent()
      .then((current) => {
        if (alive && current) {
          setShow((shown) => (shown && shown.token >= current.token ? shown : current));
        }
      })
      .catch(() => undefined);
    return () => {
      alive = false;
      for (const unlisten of unlisteners) {
        void unlisten.then((stop) => stop());
      }
    };
  }, []);

  useEffect(() => {
    document.title = show ? `ce-browser ${show.kind}` : "ce-browser popup";
  }, [show]);

  const params = useMemo(() => new URLSearchParams(show?.params ?? ""), [show?.params]);
  const host = useMemo<PopupHostState | null>(
    () => (show ? { token: show.token, level: show.level, appearanceReady } : null),
    [show, appearanceReady],
  );

  if (!show || !host) {
    return null;
  }
  return (
    <PopupHostContext.Provider value={host}>
      <Suspense key={show.token} fallback={null}>
        <PopupContent popup={show.kind} params={params} />
      </Suspense>
    </PopupHostContext.Provider>
  );
}

function UnknownPopup() {
  return (
    <PopupFrame id="popup-unknown" width={240} className="p-3 text-sm text-zinc-500">
      Unknown popup.
    </PopupFrame>
  );
}

function batchPages(raw: string | null) {
  if (!raw || !raw.startsWith("[")) {
    return undefined;
  }
  try {
    const parsed = JSON.parse(raw) as unknown;
    if (!Array.isArray(parsed)) {
      return undefined;
    }
    const pages = parsed.flatMap((item) => {
      if (!item || typeof item !== "object") {
        return [];
      }
      const record = item as { title?: unknown; url?: unknown };
      const url = typeof record.url === "string" ? record.url.trim() : "";
      if (!url || url === "ce://newtab") {
        return [];
      }
      const title = typeof record.title === "string" ? record.title.trim() : "";
      return [{ title: title || url, url }];
    });
    return pages.length > 0 ? pages : undefined;
  } catch {
    return undefined;
  }
}

function menuIndex(params: URLSearchParams) {
  const raw = params.get("index");
  if (!raw) {
    return null;
  }
  const index = Number(raw);
  return Number.isInteger(index) && index >= 0 ? index : null;
}

function bookmarkMenuTarget(params: URLSearchParams): BookmarkMenuTarget | null {
  const id = params.get("target");
  if (!id) {
    return null;
  }
  const kind = params.get("kind");
  const url = params.get("url") ?? undefined;
  return { id, kind: kind === "folder" || kind === "separator" ? kind : "link", url };
}

function PopupContent({ popup, params }: PopupPageProps) {
  switch (popup) {
    case "guest-menu":
    case "guest-tab":
      return <GuestMenu tabId={Number(params.get("id"))} context={popup === "guest-tab"} />;
    case "downloads":
      return <DownloadsPopover />;
    case "history":
      return <HistoryPopover />;
    case "bookmark-edit":
      return (
        <BookmarkEditor
          url={params.get("url") ?? ""}
          title={params.get("title") ?? ""}
          batch={batchPages(params.get("batch"))}
        />
      );
    case "bookmark-folder":
      return (
        <BookmarkFolderMenu folderId={params.get("id") ?? "bar"} dragOpened={params.get("drag") === "1"} />
      );
    case "bookmarks-bar-menu":
      return (
        <BookmarksBarContextMenu
          parentId={params.get("parent") || "bar"}
          divider={params.get("divider") === "horizontal" ? "horizontal" : "vertical"}
          target={bookmarkMenuTarget(params)}
          anchorId={params.get("anchor")}
          index={menuIndex(params)}
        />
      );
    case "bookmarks-bar-overflow":
      return <BookmarksBarOverflow ids={(params.get("ids") ?? "").split(",").filter(Boolean)} />;
    case "bookmark-add":
      return (
        <BookmarkAdd
          mode={params.get("mode") === "folder" ? "folder" : "link"}
          parentId={params.get("parent") || "bar"}
          index={menuIndex(params)}
        />
      );
    case "bookmark-rename":
      return <BookmarkRename id={params.get("id") ?? ""} />;
    case "tab-menu":
      return <TabContextMenu tabId={Number(params.get("id"))} />;
    case "address-overflow":
      return <AddressOverflowMenu params={params} />;
    case "address-bar-ellipsis-menu":
      return <AddressBarEllipsisMenu />;
    case "extensions-menu":
      return <AddressBarExtensionPopover />;
    case "status-bar":
      return <StatusBarContextMenu params={params} />;
    case "status":
      return <StatusPopover />;
    case "omnibox":
      return <AddressBarDropdownMenu />;
    case "command-palette":
      return <CommandPalette />;
    case "print-pdf":
      return <PrintPdfPopover params={params} />;
    case "page-capture":
      return <PageCapturePopover params={params} />;
    case "webpage-markdown":
      return <WebpageMarkdownPopover params={params} />;
    case "boards":
      return <BoardsPopover params={params} />;
    case "board-images":
      return <BoardImagesPopover params={params} />;
    case "board-drop":
      return <BoardDropPopover params={params} />;
    case "media-hub":
      return <MediaHub />;
    case "media-grid":
      return <MediaGrid tabId={Number(params.get("id"))} />;
    case "what-runs":
      return <WhatRunsPopover params={params} />;
    case "extract":
      return <ExtractPopover params={params} />;
    case "ad-blocker":
      return <AdBlockerPopover params={params} />;
    case "page-controls":
      return <PageControlsPopover params={params} />;
    case "clear-site-data":
      return <ClearSiteDataPopover params={params} />;
    case "network":
      return <NetworkPopover tabId={Number(params.get("id"))} />;
    case "network-speed":
      return <NetworkSpeedPopover />;
    case "translate":
      return <TranslatePopover params={params} />;
    case "password":
      return <PasswordPopover />;
    case "rewrite":
      return <RewritePopover params={params} />;
    case "reading":
      return <ReadingPopover params={params} />;
    case "extension-pin":
      return <AddressBarExtensionPinContextMenu extensionId={params.get("id") ?? ""} />;
    case "pin-menu":
      return <PinContextMenu url={params.get("url") ?? ""} />;
    case "tab-group":
      return <TabGroupFlyout groupId={Number(params.get("id"))} />;
    case "tab-group-menu":
      return <TabGroupMenu groupId={Number(params.get("id"))} />;
    case "workspaces":
      return <WorkspaceMenu />;
    case "toast":
      return <Toast params={params} />;
    case "tab-search":
      return <TabSearch params={params} />;
    case "tab-switcher":
      return <TabSwitcher params={params} />;
    case "tab-overview":
      return <TabOverview params={params} />;
    case "tab-hover":
      return <TabHoverCard tabId={Number(params.get("id"))} />;
    case "unresponsive":
      return <UnresponsivePrompt tabId={Number(params.get("id"))} />;
    case "permission":
      return <PermissionPrompt params={params} />;
    case "shopping-saved":
      return <SavedPrompt params={params} />;
    case "site-info":
      return <SiteInfoPanel tabId={Number(params.get("id"))} initialView={params.get("view") ?? ""} />;
    case "http-confirm":
      return <HttpConfirm params={params} />;
    case "selection-translate":
      return <SelectionTranslatePopover params={params} />;
    case "find-all":
      return <FindAllPopover params={params} />;
    case "shortcut-sheet":
      return <ShortcutSheet />;
    case "style-picker":
      return <StylePicker />;
    case "theme-picker":
      return <ThemePicker />;
    case "font-picker":
      return <FontPicker />;
    case "profile-switcher":
      return <ProfileSwitcher />;
    case "closing":
      return <ClosingDialog params={params} />;
    default:
      return <UnknownPopup />;
  }
}
