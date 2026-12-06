import { Fragment } from "react";
import { AppWindow, Bell, Brain, ClipboardCopy, Code, Compass, Eye, Globe, HardDrive, History, KeyRound, Layers, Lock, Monitor, Users } from "lucide-react";
import type { AgentAccess, TabInfo } from "@type/browser";
import { FavIcon } from "@/components/FavIcon";
import { Toggle } from "@/components/Toggle";
import { ACCESS_TOGGLES, type AccessToggle } from "@/lib/agent-access";
import { cn } from "@/lib/cn";
import { useTabs } from "@/lib/use-browser";

const ICONS: Record<AccessToggle, typeof Lock> = {
  readOnly: Eye,
  pageNavigation: Compass,
  tabs: Layers,
  browserData: History,
  files: HardDrive,
  clipboard: ClipboardCopy,
  memory: Brain,
  helpers: Users,
  scripts: Code,
  notifications: Bell,
  desktop: Monitor,
  passwordAutofill: KeyRound,
};

type Props = {
  id: string;
  access: AgentAccess;
  onChange: (access: AgentAccess) => void;
  /** Whether the menu changes the run on show or the next task. */
  scope: "run" | "next";
  /** Site of the selected tab, shown for "This site" before a run fills its own in. */
  currentSite: string;
  /** Settings that switch some access off for every run. */
  blockedBySettings: Partial<Record<AccessToggle, string>>;
};

/** Which sites and which parts of the browser the agent may reach. */
export function AgentAccessOptions({ id, access, onChange, scope, currentSite, blockedBySettings }: Props) {
  const site = access.site || currentSite;
  const tabsState = useTabs();

  const siteOption = (value: AgentAccess["sites"], Icon: typeof Lock, label: string, hint: string) => {
    const selected = access.sites === value;
    return (
      <button
        id={`${id}-sites-${value}`}
        type="button"
        role="radio"
        aria-checked={selected}
        className={cn(
          "flex w-full items-start gap-2 rounded-md px-2 py-1.5 text-left ring-1 ring-transparent hover:bg-zinc-800/70",
          selected && "bg-zinc-800 ring-sky-800",
        )}
        onClick={() => onChange({ ...access, sites: value, site: value === "site" ? access.site : "" })}
      >
        <Icon id={`${id}-sites-${value}-icon`} className={cn("mt-0.5 size-3.5 shrink-0", selected ? "text-sky-400" : "text-zinc-500")} aria-hidden />
        <span id={`${id}-sites-${value}-body`} className="min-w-0">
          <span id={`${id}-sites-${value}-label`} className="block text-xs text-zinc-100">
            {label}
          </span>
          <span id={`${id}-sites-${value}-hint`} className="block text-[11px] text-zinc-500">
            {hint}
          </span>
        </span>
      </button>
    );
  };

  return (
    <div id={id}>
      <div id={`${id}-title`} className="mb-1.5 flex items-baseline justify-between px-1">
            <span id={`${id}-title-text`} className="text-xs font-semibold text-zinc-100">
              What the agent can reach
            </span>
            <span id={`${id}-scope`} className="text-[10px] text-zinc-500">
              {scope === "run" ? "This run, now" : "Next task"}
            </span>
          </div>
          <div id={`${id}-sites`} role="radiogroup" aria-label="Websites" className="mb-2 flex flex-col gap-1">
            {siteOption("site", AppWindow, site ? `This site: ${site}` : "This site", "Only pages on this site. Leaving it is refused.")}
            {siteOption("browser", Globe, "Whole browser", "Any site automation may use. Blocked sites stay off.")}
          </div>
          <ul id={`${id}-toggles`} className="flex flex-col border-t border-zinc-800 pt-1.5">
            {ACCESS_TOGGLES.filter((item) => item.key !== "desktop" || !blockedBySettings.desktop).map((item) => {
              const Icon = ICONS[item.key];
              const blocked = blockedBySettings[item.key];
              const needsTabs = item.key === "helpers" && !access.tabs;
              const staying = item.key === "pageNavigation" && !access.pageNavigation;
              const hint = blocked
                ?? (needsTabs
                  ? "Turn on other tabs to use helpers."
                  : staying
                    ? site
                      ? `Stay on ${site}. Clicks to its other pages still work. Searching or opening another website in this tab does not.`
                      : "Stay on this site. Clicks to its other pages still work. Searching or opening another website in this tab does not."
                    : item.hint);
              return (
                <Fragment key={item.key}>
                <li id={`${id}-${item.key}`} className="flex items-center gap-2 rounded-md px-1 py-1" title={hint}>
                  <Icon id={`${id}-${item.key}-icon`} className="size-3.5 shrink-0 text-zinc-500" aria-hidden />
                  <span id={`${id}-${item.key}-body`} className="min-w-0 flex-1">
                    <span id={`${id}-${item.key}-label`} className={cn("block text-xs", blocked ? "text-zinc-500" : "text-zinc-100")}>
                      {item.label}
                    </span>
                    <span id={`${id}-${item.key}-hint`} className="block truncate text-[10px] text-zinc-500">
                      {hint}
                    </span>
                  </span>
                  <Toggle
                    id={`${id}-${item.key}-toggle`}
                    size="sm"
                    checked={access[item.key] && !blocked}
                    disabled={!!blocked}
                    aria-label={item.label}
                    onChange={(checked) => onChange({ ...access, [item.key]: checked })}
                  />
                </li>
                {item.key === "tabs" && access.tabs && !blocked ? (
                  <TabPicker
                    id={`${id}-tab-picker`}
                    access={access}
                    tabs={tabsState.windowTabs}
                    activeId={tabsState.activeId}
                    onChange={onChange}
                  />
                ) : null}
                </Fragment>
              );
            })}
          </ul>
      <p id={`${id}-footer`} className="mt-1.5 border-t border-zinc-800 px-1 pt-1.5 text-[10px] text-zinc-500">
        The browser&apos;s own pages and sites blocked in Settings are always off.
      </p>
    </div>
  );
}

type TabPickerProps = {
  id: string;
  access: AgentAccess;
  tabs: TabInfo[];
  activeId: number | null;
  onChange: (access: AgentAccess) => void;
};

/** All tabs, or only the tabs the user ticks. The run's own tab and tabs it opens stay reachable. */
function TabPicker({ id, access, tabs, activeId, onChange }: TabPickerProps) {
  const chosen = access.allowedTabs ?? [];
  const limited = chosen.length > 0;
  const live = new Set(tabs.map((tab) => tab.id));
  const missing = chosen.filter((tabId) => !live.has(tabId)).length;

  const setChosen = (next: number[]) => onChange({ ...access, allowedTabs: next });
  const toggleTab = (tabId: number, on: boolean) => {
    const next = on ? [...chosen.filter((item) => item !== tabId), tabId] : chosen.filter((item) => item !== tabId);
    // An empty list means every tab, so keep at least one tab ticked while limited.
    if (next.length === 0) {
      return;
    }
    setChosen(next);
  };

  const mode = (value: "all" | "chosen", label: string) => {
    const selected = value === "chosen" ? limited : !limited;
    return (
      <button
        id={`${id}-mode-${value}`}
        type="button"
        role="radio"
        aria-checked={selected}
        className={cn(
          "h-6 flex-1 rounded px-2 text-[11px] font-medium transition-colors",
          selected ? "bg-sky-500/15 text-sky-300" : "text-zinc-400 hover:text-zinc-200",
        )}
        onClick={() => {
          if (value === "all") {
            setChosen([]);
          } else if (!limited) {
            const first = activeId ?? tabs[0]?.id;
            if (first != null) {
              setChosen([first]);
            }
          }
        }}
      >
        {label}
      </button>
    );
  };

  return (
    <li id={id} className="mb-1 ml-6 mr-1 flex flex-col gap-1.5 rounded-md bg-zinc-950/60 p-1.5 ring-1 ring-zinc-800">
      <div id={`${id}-modes`} role="radiogroup" aria-label="Which tabs" className="flex rounded-md bg-zinc-900 p-0.5 ring-1 ring-zinc-800">
        {mode("all", "All tabs")}
        {mode("chosen", "Only these tabs")}
      </div>
      {limited ? (
        <>
          <ul id={`${id}-list`} className="flex max-h-48 flex-col gap-0.5 overflow-y-auto overflow-x-hidden">
            {tabs.map((tab) => {
              const checked = chosen.includes(tab.id);
              const last = checked && chosen.length === 1;
              return (
                <li key={tab.id} id={`${id}-tab-${tab.id}`}>
                  <label
                    id={`${id}-tab-${tab.id}-label`}
                    title={last ? "Keep at least one tab, or choose All tabs" : tab.url}
                    className={cn(
                      "flex min-w-0 cursor-pointer items-center gap-2 rounded px-1.5 py-1 hover:bg-zinc-800/70",
                      last && "cursor-default",
                    )}
                  >
                    <input
                      id={`${id}-tab-${tab.id}-check`}
                      type="checkbox"
                      className="size-3.5 shrink-0 accent-sky-500"
                      checked={checked}
                      disabled={last}
                      onChange={(event) => toggleTab(tab.id, event.target.checked)}
                    />
                    <FavIcon id={`${id}-tab-${tab.id}-icon`} url={tab.url} src={tab.favicon} className="size-3.5 shrink-0" />
                    <span id={`${id}-tab-${tab.id}-title`} className="min-w-0 flex-1 truncate text-[11px] text-zinc-200">
                      {tab.title || tab.url || "New tab"}
                    </span>
                    {tab.id === activeId ? (
                      <span id={`${id}-tab-${tab.id}-current`} className="shrink-0 text-[10px] text-zinc-500">
                        current
                      </span>
                    ) : null}
                  </label>
                </li>
              );
            })}
          </ul>
          <p id={`${id}-hint`} className="px-1 text-[10px] leading-4 text-zinc-500">
            {chosen.length} of {tabs.length} tab{tabs.length === 1 ? "" : "s"} allowed. The agent&apos;s own tab and tabs it opens
            stay reachable.{missing > 0 ? ` ${missing} chosen tab${missing === 1 ? " is" : "s are"} closed.` : ""}
          </p>
        </>
      ) : null}
    </li>
  );
}
