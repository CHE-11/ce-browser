import { useState } from "react";
import { CornerDownRight, Eye, GitCompareArrows, Pause, Play, RotateCcw, Search, Square, Trash2, X } from "lucide-react";
import type { AgentRun, TabInfo } from "@type/browser";
import { Button } from "@/components/Button";
import { IconButton } from "@/components/IconButton";
import { cn } from "@/lib/cn";
import { isActiveRun } from "@/lib/use-agent-run";
import { formatTokens, inputClassName, STATUS_TEXT, STATUS_TONE } from "./agent-styles";

type Props = {
  runs: AgentRun[];
  tabs: TabInfo[];
  selectedId: number | null;
  onSelect: (id: number) => void;
  onDelete: (id: number) => void;
  onClear: () => void;
  onClose: () => void;
  onShowTab: (tabId: number) => void;
  onPause?: (id: number) => void;
  onResume?: (id: number) => void;
  onStop?: (id: number) => void;
  onDuplicate?: (run: AgentRun) => void;
  onCompare?: (runId: number) => void;
};

type RunFilter = "all" | "active" | "needs_you" | "failed" | "helpers";

function needsUser(run: AgentRun) {
  return !!run.approval || run.status === "waiting" || run.status === "paused" || !!run.dialog;
}

function startOfToday() {
  const now = new Date();
  return new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
}

function when(at: number, today: number) {
  const date = new Date(at);
  return at >= today
    ? date.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })
    : date.toLocaleDateString([], { month: "short", day: "numeric" });
}

/** Every task in this window, searchable, with helpers under the task that started them. */
export function AgentRunList({
  runs,
  tabs,
  selectedId,
  onSelect,
  onDelete,
  onClear,
  onClose,
  onShowTab,
  onPause,
  onResume,
  onStop,
  onDuplicate,
  onCompare,
}: Props) {
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<RunFilter>("all");
  const needle = query.trim().toLowerCase();
  const tabTitle = (tabId: number) => {
    const tab = tabs.find((item) => item.id === tabId);
    if (!tab) {
      return `Tab ${tabId}`;
    }
    return tab.title || tab.url || `Tab ${tabId}`;
  };
  const matches = (run: AgentRun) =>
    !needle ||
    run.goal.toLowerCase().includes(needle) ||
    run.result.toLowerCase().includes(needle) ||
    tabTitle(run.tabId).toLowerCase().includes(needle);

  const counts = {
    all: runs.length,
    active: runs.filter((run) => isActiveRun(run)).length,
    needs_you: runs.filter(needsUser).length,
    failed: runs.filter((run) => run.status === "failed").length,
    helpers: runs.filter((run) => run.parent !== null).length,
  };

  const filterChips: { id: RunFilter; label: string; count: number }[] = [
    { id: "all", label: "All", count: counts.all },
    { id: "active", label: "Active", count: counts.active },
    { id: "needs_you", label: "Needs you", count: counts.needs_you },
    { id: "failed", label: "Failed", count: counts.failed },
    { id: "helpers", label: "Helpers", count: counts.helpers },
  ];

  const matchesFilter = (run: AgentRun) => {
    switch (filter) {
      case "active":
        return isActiveRun(run);
      case "needs_you":
        return needsUser(run);
      case "failed":
        return run.status === "failed";
      case "helpers":
        return run.parent !== null;
      default:
        return true;
    }
  };

  const ids = new Set(runs.map((run) => run.id));
  const childCountByParent = new Map<number, number>();
  for (const run of runs) {
    if (run.parent !== null) {
      childCountByParent.set(run.parent, (childCountByParent.get(run.parent) ?? 0) + 1);
    }
  }

  let visibleRoots: AgentRun[];
  let childrenFor: (root: AgentRun) => AgentRun[];
  if (filter === "all") {
    const roots = runs.filter((run) => run.parent === null || !ids.has(run.parent));
    visibleRoots = roots.filter((run) => matches(run) || runs.some((child) => child.parent === run.id && matches(child)));
    childrenFor = (root) =>
      runs.filter((child) => child.parent === root.id && (!needle || matches(root) || matches(child)));
  } else {
    const filtered = runs.filter((run) => matchesFilter(run) && matches(run));
    const filteredIds = new Set(filtered.map((run) => run.id));
    visibleRoots = filtered.filter((run) => run.parent === null || !filteredIds.has(run.parent));
    childrenFor = (root) => filtered.filter((child) => child.parent === root.id);
  }

  const today = startOfToday();
  const groups = [
    { id: "today", label: "Today", runs: visibleRoots.filter((run) => run.started >= today) },
    { id: "earlier", label: "Earlier", runs: visibleRoots.filter((run) => run.started < today) },
  ].filter((group) => group.runs.length > 0);
  const finished = runs.some((run) => !isActiveRun(run));

  const row = (run: AgentRun, child: boolean) => {
    const active = isActiveRun(run);
    const totalTokens = run.tokensIn + run.tokensOut;
    const helperCount = childCountByParent.get(run.id) ?? 0;
    return (
      <li
        id={`agent-runs-item-${run.id}`}
        key={run.id}
        className={cn("group flex items-start gap-1", child && "ml-3 border-l border-zinc-800 pl-1.5")}
      >
        <button
          id={`agent-runs-item-${run.id}-open`}
          type="button"
          className={cn(
            "flex min-w-0 flex-1 items-start gap-2 rounded-md px-2 py-1.5 text-left hover:bg-zinc-800/80",
            selectedId === run.id && "bg-zinc-800 ring-1 ring-zinc-700",
          )}
          onClick={() => onSelect(run.id)}
        >
          {child ? (
            <CornerDownRight id={`agent-runs-item-${run.id}-tree`} className="mt-1 size-3 shrink-0 text-zinc-600" aria-hidden />
          ) : null}
          <span
            id={`agent-runs-item-${run.id}-dot`}
            className={cn("mt-1.5 size-2 shrink-0 rounded-full", STATUS_TONE[run.status], active && "animate-pulse")}
          />
          <span id={`agent-runs-item-${run.id}-body`} className="min-w-0 flex-1">
            <span id={`agent-runs-item-${run.id}-goal`} className="line-clamp-2 text-xs text-zinc-100">
              {child ? (
                <span className="mr-1 inline-block rounded bg-zinc-800 px-1 py-0 text-[9px] font-medium uppercase tracking-wide text-zinc-400">
                  Helper
                </span>
              ) : null}
              {run.goal}
            </span>
            <span id={`agent-runs-item-${run.id}-badges`} className="mt-1 flex flex-wrap items-center gap-1 text-[10px]">
              <span
                className={cn(
                  "rounded px-1 py-0 ring-1",
                  run.approval
                    ? "bg-amber-950/50 text-amber-200 ring-amber-800/60"
                    : run.status === "failed"
                      ? "bg-red-950/40 text-red-300 ring-red-900/60"
                      : active
                        ? "bg-sky-950/40 text-sky-300 ring-sky-900/60"
                        : "bg-zinc-900 text-zinc-400 ring-zinc-800",
                )}
              >
                {run.approval ? "Needs you" : STATUS_TEXT[run.status]}
              </span>
              <span className="rounded bg-zinc-900 px-1 py-0 text-zinc-400 ring-1 ring-zinc-800">
                {run.actions} {run.actions === 1 ? "action" : "actions"}
              </span>
              {totalTokens > 0 ? (
                <span className="rounded bg-zinc-900 px-1 py-0 text-zinc-400 ring-1 ring-zinc-800">
                  {formatTokens(totalTokens)} tok
                </span>
              ) : null}
              {!child && helperCount > 0 ? (
                <span className="rounded bg-zinc-900 px-1 py-0 text-sky-400 ring-1 ring-zinc-800">
                  {helperCount} {helperCount === 1 ? "helper" : "helpers"}
                </span>
              ) : null}
              {run.source === "mcp" ? (
                <span className="rounded bg-zinc-900 px-1 py-0 text-zinc-400 ring-1 ring-zinc-800">MCP</span>
              ) : null}
            </span>
            <span id={`agent-runs-item-${run.id}-meta`} className="mt-0.5 block truncate text-[10px] text-zinc-500">
              {[run.background ? "background" : null, `Tab · ${tabTitle(run.tabId)}`, when(run.started, today)].filter(Boolean).join(" · ")}
            </span>
          </span>
        </button>
        <div id={`agent-runs-item-${run.id}-actions`} className="mt-1 flex shrink-0 items-center gap-0.5">
          {active && run.status === "paused" && onResume ? (
            <IconButton
              id={`agent-runs-item-${run.id}-resume`}
              label="Resume task"
              className="size-6 text-sky-400 hover:text-sky-300"
              onClick={() => onResume(run.id)}
            >
              <Play id={`agent-runs-item-${run.id}-resume-icon`} aria-hidden />
            </IconButton>
          ) : active && run.source === "agent" && onPause ? (
            <IconButton
              id={`agent-runs-item-${run.id}-pause`}
              label="Pause / Take over"
              className="size-6 text-zinc-400 hover:text-zinc-100"
              onClick={() => onPause(run.id)}
            >
              <Pause id={`agent-runs-item-${run.id}-pause-icon`} aria-hidden />
            </IconButton>
          ) : null}
          {active && onStop ? (
            <IconButton
              id={`agent-runs-item-${run.id}-stop`}
              label="Stop task"
              className="size-6 text-red-400 hover:text-red-300"
              onClick={() => onStop(run.id)}
            >
              <Square id={`agent-runs-item-${run.id}-stop-icon`} aria-hidden />
            </IconButton>
          ) : null}
          {!active && onDuplicate ? (
            <IconButton
              id={`agent-runs-item-${run.id}-duplicate`}
              label="Re-run / Duplicate task"
              className="size-6 opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
              onClick={() => onDuplicate(run)}
            >
              <RotateCcw id={`agent-runs-item-${run.id}-duplicate-icon`} aria-hidden />
            </IconButton>
          ) : null}
          {onCompare && runs.length >= 2 ? (
            <IconButton
              id={`agent-runs-item-${run.id}-compare`}
              label="Compare with another run"
              className="size-6 opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
              onClick={() => onCompare(run.id)}
            >
              <GitCompareArrows id={`agent-runs-item-${run.id}-compare-icon`} aria-hidden />
            </IconButton>
          ) : null}
          <IconButton
            id={`agent-runs-item-${run.id}-tab`}
            label="Jump to its tab"
            className="size-6 opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
            onClick={() => onShowTab(run.tabId)}
          >
            <Eye id={`agent-runs-item-${run.id}-tab-icon`} aria-hidden />
          </IconButton>
          <IconButton
            id={`agent-runs-item-${run.id}-delete`}
            label="Delete this task"
            className="size-6 opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
            onClick={() => onDelete(run.id)}
          >
            <Trash2 id={`agent-runs-item-${run.id}-delete-icon`} aria-hidden />
          </IconButton>
        </div>
      </li>
    );
  };

  return (
    <section id="agent-runs" aria-label="Tasks" className="flex min-h-0 flex-1 flex-col">
      <div id="agent-runs-toolbar" className="flex shrink-0 items-center gap-2 px-3 pt-2 pb-1.5">
        <div id="agent-runs-search" className="relative min-w-0 flex-1">
          <Search id="agent-runs-search-icon" className="pointer-events-none absolute left-2 top-1/2 size-3.5 -translate-y-1/2 text-zinc-500" aria-hidden />
          <input
            id="agent-runs-search-input"
            className={cn(inputClassName, "h-7 py-1 pl-7 text-xs")}
            placeholder="Search tasks"
            value={query}
            autoFocus
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Escape") {
                event.stopPropagation();
                onClose();
              }
            }}
          />
        </div>
        <IconButton id="agent-runs-close" label="Back to the task" className="size-7" onClick={onClose}>
          <X id="agent-runs-close-icon" aria-hidden />
        </IconButton>
      </div>
      <div id="agent-runs-filters" role="tablist" aria-label="Filter tasks" className="flex shrink-0 flex-wrap gap-1 border-b border-zinc-800/80 px-3 pb-2">
        {filterChips.map((chip) => {
          const selected = filter === chip.id;
          return (
            <button
              id={`agent-runs-filter-${chip.id}`}
              key={chip.id}
              type="button"
              role="tab"
              aria-selected={selected}
              className={cn(
                "inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 text-[11px] transition-colors ring-1",
                selected
                  ? "bg-sky-950/60 font-medium text-sky-300 ring-sky-700/70"
                  : "bg-zinc-900 text-zinc-400 ring-zinc-800 hover:bg-zinc-800 hover:text-zinc-200",
              )}
              onClick={() => setFilter(chip.id)}
            >
              <span>{chip.label}</span>
              <span
                id={`agent-runs-filter-${chip.id}-count`}
                className={cn("rounded px-1 text-[10px]", selected ? "bg-sky-900/70 text-sky-200" : "bg-zinc-800 text-zinc-500")}
              >
                {chip.count}
              </span>
            </button>
          );
        })}
      </div>
      <div id="agent-runs-scroll" className="min-h-0 flex-1 overflow-y-auto px-2 pb-2">
        {groups.length === 0 ? (
          <p id="agent-runs-empty" className="px-2 py-6 text-center text-xs text-zinc-500">
            {needle || filter !== "all" ? "No tasks match." : "No tasks yet."}
          </p>
        ) : (
          groups.map((group) => (
            <div id={`agent-runs-group-${group.id}`} key={group.id} className="mb-2">
              <h2 id={`agent-runs-group-${group.id}-title`} className="px-2 pb-1 pt-2 text-[10px] font-semibold uppercase tracking-wide text-zinc-500">
                {group.label}
              </h2>
              <ul id={`agent-runs-group-${group.id}-list`} className="flex flex-col gap-0.5">
                {group.runs.flatMap((run) => [
                  row(run, filter === "helpers" || (run.parent !== null && !visibleRoots.some((r) => r.id === run.parent))),
                  ...childrenFor(run).map((child) => row(child, true)),
                ])}
              </ul>
            </div>
          ))
        )}
      </div>
      {finished ? (
        <div id="agent-runs-footer" className="shrink-0 border-t border-zinc-800 px-3 py-2">
          <Button id="agent-runs-clear" size="xs" variant="ghost" className="w-full" onClick={onClear}>
            <Trash2 id="agent-runs-clear-icon" className="size-3" aria-hidden />
            Clear finished tasks
          </Button>
        </div>
      ) : null}
    </section>
  );
}
