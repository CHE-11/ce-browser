import { Fragment, useEffect, useState, type ReactNode } from "react";
import { Bookmark, Download, Folder, History, Keyboard, LayoutGrid, Paintbrush, PanelLeftClose, PanelLeftOpen, Puzzle, Settings } from "lucide-react";
import { chromeVarStyle, menuIconClass, menuRowClass } from "../lib/chrome-metrics";
import { cn } from "../lib/cn";
import { focusRing } from "../lib/focus-ring";
import { goToPage } from "../lib/route";
import { useAppearanceFromSettings, useSettings } from "../lib/use-browser";

export const PAGE_NAV = [
  { page: "bookmarks", label: "Bookmarks", icon: Bookmark },
  { page: "boards", label: "Boards", icon: LayoutGrid },
  { page: "downloads", label: "Downloads", icon: Download },
  { page: "files", label: "Files", icon: Folder },
  { page: "history", label: "History", icon: History },
  { page: "extensions", label: "Extensions", icon: Puzzle },
  { page: "styles", label: "Styles", icon: Paintbrush },
  { page: "shortcuts", label: "Shortcuts", icon: Keyboard },
  { page: "settings", label: "Settings", icon: Settings },
] as const;

export type BrowserPage = (typeof PAGE_NAV)[number]["page"];

export function pageNavClassName(lockHorizontalScroll = false) {
  return cn(
    "flex w-56 shrink-0 flex-col gap-1 overflow-y-auto border-r border-zinc-800 p-3",
    lockHorizontalScroll && "overflow-x-hidden overscroll-x-none",
  );
}

const pageNavItemClass = "flex min-w-0 items-center gap-3 rounded-md text-left text-zinc-300 hover:bg-zinc-900 hover:text-zinc-100";

/** Page links. Height, padding, text, and icons follow the saved menu style. */
export function pageNavButtonClass(active: boolean) {
  return cn(pageNavItemClass, menuRowClass, focusRing, active && "bg-sky-950 text-sky-300 hover:bg-sky-950");
}

/** Settings sections. Text is 90% of the page links. Top and bottom padding is half of the menu padding, then 80%. */
export function pageNavOutlineClass(active: boolean) {
  return cn(
    pageNavItemClass,
    "h-auto px-[calc(var(--menu-padding)*0.8)] py-[calc(var(--menu-padding)*0.4)] text-[length:calc(var(--menu-text)*0.9)] leading-tight",
    focusRing,
    active && "bg-sky-950 text-sky-300 hover:bg-sky-950",
  );
}

// Each tab has its own webview. Keep the choice across page remounts.
let sidebarCollapsed = false;

export function PageNav({
  id,
  page,
  label = "Pages",
  lockHorizontalScroll = false,
  children,
}: {
  id: string;
  page: BrowserPage;
  label?: string;
  lockHorizontalScroll?: boolean;
  children?: ReactNode;
}) {
  const settings = useSettings();
  const [collapsed, setCollapsed] = useState(sidebarCollapsed);
  const ToggleIcon = collapsed ? PanelLeftOpen : PanelLeftClose;
  const toggleLabel = collapsed ? "Expand sidebar" : "Collapse sidebar";
  return (
    <nav
      id={`${id}-nav`}
      aria-label={label}
      style={chromeVarStyle(settings)}
      className={cn(pageNavClassName(lockHorizontalScroll), collapsed && "w-16 px-2")}
    >
      <div id={`${id}-nav-top`} className={cn("flex shrink-0 items-center pb-2", collapsed && "justify-center")}>
        {!collapsed && (
          <span id={`${id}-nav-brand`} className="flex-1 pl-[var(--menu-padding)] text-[length:var(--menu-text)] font-semibold text-zinc-400">
            ce-browser
          </span>
        )}
        <button
          id={`${id}-nav-toggle`}
          type="button"
          title={toggleLabel}
          aria-label={toggleLabel}
          aria-expanded={!collapsed}
          className={cn(pageNavItemClass, focusRing, "size-8 justify-center")}
          onClick={() => {
            sidebarCollapsed = !collapsed;
            setCollapsed(sidebarCollapsed);
          }}
        >
          <ToggleIcon id={`${id}-nav-toggle-icon`} className="size-4" aria-hidden />
        </button>
      </div>
      {PAGE_NAV.map((item) => (
        <Fragment key={item.page}>
          <button
            id={`${id}-nav-${item.page}`}
            type="button"
            aria-current={item.page === page ? "page" : undefined}
            title={collapsed ? item.label : undefined}
            className={cn(pageNavButtonClass(item.page === page), "shrink-0", collapsed && "justify-center px-0")}
            onClick={() => goToPage(item.page)}
          >
            <item.icon id={`${id}-nav-${item.page}-icon`} className={menuIconClass} aria-hidden />
            <span id={`${id}-nav-${item.page}-label`} className={collapsed ? "sr-only" : "min-w-0 flex-1 truncate"}>
              {item.label}
            </span>
          </button>
          {!collapsed && item.page === page ? children : null}
        </Fragment>
      ))}
    </nav>
  );
}

type PageShellProps = {
  id: string;
  page: BrowserPage;
  title: string;
  actions?: ReactNode;
  nav?: ReactNode;
  lockHorizontalScroll?: boolean;
  /** The body fills the page height and does not pad or scroll on its own. */
  flush?: boolean;
  children: ReactNode;
};

export function PageShell({ id, page, title, actions, nav, lockHorizontalScroll = false, flush = false, children }: PageShellProps) {
  useAppearanceFromSettings();

  useEffect(() => {
    document.title = title;
  }, [title]);

  useEffect(() => {
    if (!lockHorizontalScroll) {
      return undefined;
    }
    const targets = [document.documentElement, document.body];
    const previous = targets.map((node) => ({ overflowX: node.style.overflowX, overscrollBehaviorX: node.style.overscrollBehaviorX }));
    for (const node of targets) {
      node.style.overflowX = "hidden";
      node.style.overscrollBehaviorX = "none";
    }
    return () => {
      targets.forEach((node, index) => {
        node.style.overflowX = previous[index].overflowX;
        node.style.overscrollBehaviorX = previous[index].overscrollBehaviorX;
      });
    };
  }, [lockHorizontalScroll]);

  const scrollLock = lockHorizontalScroll && "overflow-x-hidden overscroll-x-none";

  return (
    <div id={id} className={cn("flex h-full bg-zinc-950 text-zinc-100", lockHorizontalScroll && "overflow-hidden")}>
      {nav ?? <PageNav id={id} page={page} lockHorizontalScroll={lockHorizontalScroll} />}
      <main id={`${id}-main`} className="flex min-w-0 flex-1 flex-col">
        <header id={`${id}-header`} className="flex h-16 shrink-0 items-center justify-between gap-4 border-b border-zinc-800 px-8">
          <h1 id={`${id}-title`} className="text-xl font-semibold">
            {title}
          </h1>
          <div id={`${id}-actions`} className="flex items-center gap-2">
            {actions}
          </div>
        </header>
        <div
          id={`${id}-body`}
          className={cn("min-h-0 flex-1", flush ? "flex flex-col overflow-hidden" : "overflow-y-auto px-8 py-6", scrollLock)}
        >
          {children}
        </div>
      </main>
    </div>
  );
}
