import type { AgentAccess, DesktopProgramRef } from "@type/browser";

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

export type AccessToggle = Exclude<
  keyof AgentAccess,
  "sites" | "site" | "allowedTabs" | "desktopScope" | "allowedWindows" | "allowedPrograms"
>;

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
  {
    key: "desktop",
    label: "Desktop",
    hint: "Use the mouse and keyboard on the whole desktop, or only the windows you pick. It can open a program only after you allow that program. Settings must allow desktop control too.",
  },
  {
    key: "passwordAutofill",
    label: "Password autofill",
    hint: "Autofill from Bitwarden or another password manager without reading passwords.",
  },
];

/** Older saved choices miss newer keys; those get the default. */
export function withDefaults(access: Partial<AgentAccess> | null | undefined): AgentAccess {
  const merged = { ...DEFAULT_ACCESS, ...(access ?? {}) };
  const windows = Array.isArray(merged.allowedWindows) ? merged.allowedWindows : [];
  return {
    ...merged,
    sites: merged.sites === "site" ? "site" : "browser",
    allowedTabs: Array.isArray(merged.allowedTabs) ? merged.allowedTabs : [],
    desktopScope: merged.desktopScope === "windows" ? "windows" : "desktop",
    allowedWindows: windows.filter(
      (window) => window && typeof window.id === "string" && window.id !== "" && window.id !== "0",
    ),
    allowedPrograms: cleanPrograms(merged.allowedPrograms),
  };
}

function cleanPrograms(value: unknown): DesktopProgramRef[] {
  if (!Array.isArray(value)) {
    return [];
  }
  const seen = new Set<string>();
  const programs: DesktopProgramRef[] = [];
  for (const item of value) {
    if (!item || typeof item !== "object") {
      continue;
    }
    const record = item as Partial<DesktopProgramRef>;
    const exe = typeof record.exe === "string" ? record.exe.trim() : "";
    const path = typeof record.path === "string" ? record.path.trim() : "";
    const name = typeof record.name === "string" && record.name.trim() ? record.name.trim() : exe;
    const key = exe.toLowerCase();
    if (!exe || !path || exe.includes("\\") || exe.includes("/") || seen.has(key)) {
      continue;
    }
    seen.add(key);
    programs.push({ name, exe, path });
    if (programs.length >= 32) {
      break;
    }
  }
  return programs;
}

/** A few words for the lock button: where the run may go and how much is off. */
export function accessSummary(access: AgentAccess) {
  const normalized = withDefaults(access);
  const where = normalized.sites === "site" ? normalized.site || "This site" : "Whole browser";
  const off = ACCESS_TOGGLES.filter(
    (item) =>
      item.key !== "readOnly" &&
      item.key !== "scripts" &&
      item.key !== "desktop" &&
      item.key !== "passwordAutofill" &&
      !normalized[item.key],
  ).length;
  const programCount = normalized.allowedPrograms?.length ?? 0;
  const programNote = normalized.desktop
    ? programCount === 0
      ? " · no programs"
      : ` · ${programCount} program${programCount === 1 ? "" : "s"}`
    : "";
  const desktopNote = normalized.desktop
    ? normalized.desktopScope === "windows"
      ? ` · ${normalized.allowedWindows?.length ?? 0} window${(normalized.allowedWindows?.length ?? 0) === 1 ? "" : "s"}${programNote}`
      : ` · Whole desktop${programNote}`
    : "";
  if (normalized.readOnly) {
    return `${where} · Read-only${desktopNote}`;
  }
  const limitedTabs = normalized.tabs && (normalized.allowedTabs?.length ?? 0) > 0;
  const tabsNote = limitedTabs
    ? ` · ${normalized.allowedTabs!.length} tab${normalized.allowedTabs!.length === 1 ? "" : "s"}`
    : "";
  return off > 0 ? `${where}${tabsNote}${desktopNote} · ${off} off` : `${where}${tabsNote}${desktopNote}`;
}
