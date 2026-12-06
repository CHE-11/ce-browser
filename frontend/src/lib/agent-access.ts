import type { AgentAccess } from "@type/browser";

export const DEFAULT_ACCESS: AgentAccess = {
  sites: "browser",
  site: "",
  readOnly: false,
  pageNavigation: true,
  tabs: true,
  browserData: true,
  files: true,
  clipboard: true,
  memory: true,
  helpers: true,
  scripts: false,
  notifications: true,
  desktop: false,
  passwordAutofill: false,
  allowedTabs: [],
};

export type AccessToggle = Exclude<keyof AgentAccess, "sites" | "site" | "allowedTabs">;

export const ACCESS_TOGGLES: { key: AccessToggle; label: string; hint: string }[] = [
  {
    key: "readOnly",
    label: "Read-only mode",
    hint: "Browse, read, and extract only. Blocks clicking, typing, scripts, and saving.",
  },
  {
    key: "pageNavigation",
    label: "Page navigation",
    hint: "Load another website or a search in this tab. Off, the agent stays on this site and can still click through its pages.",
  },
  { key: "tabs", label: "Other tabs", hint: "Open, read, switch to, and close tabs in this window." },
  { key: "browserData", label: "Browser data", hint: "History, bookmarks, downloads, boards, and your saved flows." },
  { key: "files", label: "Filesystem", hint: "Save files to Downloads\\ce-agent and upload files to pages." },
  { key: "clipboard", label: "Clipboard", hint: "Put text on the clipboard." },
  { key: "memory", label: "Memory", hint: "Read and keep notes across runs." },
  { key: "helpers", label: "Helper agents", hint: "Start helpers in background tabs. Needs other tabs." },
  { key: "scripts", label: "Page scripts", hint: "Run JavaScript in pages. Settings must allow it too." },
  { key: "notifications", label: "Notifications", hint: "Show Windows notifications." },
  { key: "desktop", label: "Desktop", hint: "Use the mouse and keyboard outside the browser. Settings must allow it too." },
  {
    key: "passwordAutofill",
    label: "Password autofill",
    hint: "Autofill from Bitwarden or another password manager without reading passwords.",
  },
];

/** Older saved choices miss newer keys; those get the default. */
export function withDefaults(access: Partial<AgentAccess> | null | undefined): AgentAccess {
  const merged = { ...DEFAULT_ACCESS, ...(access ?? {}) };
  return {
    ...merged,
    sites: merged.sites === "site" ? "site" : "browser",
    allowedTabs: Array.isArray(merged.allowedTabs) ? merged.allowedTabs : [],
  };
}

/** A few words for the lock button: where the run may go and how much is off. */
export function accessSummary(access: AgentAccess) {
  const where = access.sites === "site" ? access.site || "This site" : "Whole browser";
  const off = ACCESS_TOGGLES.filter(
    (item) =>
      item.key !== "readOnly" &&
      item.key !== "scripts" &&
      item.key !== "desktop" &&
      item.key !== "passwordAutofill" &&
      !access[item.key],
  ).length;
  if (access.readOnly) {
    return `${where} · Read-only`;
  }
  const limitedTabs = access.tabs && (access.allowedTabs?.length ?? 0) > 0;
  const tabsNote = limitedTabs ? ` · ${access.allowedTabs!.length} tab${access.allowedTabs!.length === 1 ? "" : "s"}` : "";
  return off > 0 ? `${where}${tabsNote} · ${off} off` : `${where}${tabsNote}`;
}
