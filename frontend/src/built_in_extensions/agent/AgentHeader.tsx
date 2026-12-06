import { Brain, Columns2, ExternalLink, GitCompareArrows, GraduationCap, History, PanelRight, Plus, Settings, Users } from "lucide-react";
import type { AgentAccess, AgentAutonomy, TabInfo } from "@type/browser";
import { IconButton } from "@/components/IconButton";
import type { AccessToggle } from "@/lib/agent-access";
import { activateTab, createTab, navigate } from "@/lib/browser-client";
import { cn } from "@/lib/cn";
import { AgentAutonomyPicker } from "./AgentAutonomyPicker";
import { AgentPermissionsMenu } from "./AgentPermissionsMenu";

const AI_SETTINGS_URL = "ce://settings?focus=settings-ai";
const AGENT_PAGE_URL = "ce://agent";

export type AgentPanelView = "run" | "runs" | "memory" | "training" | "diff" | "swarm" | "arena" | "inspector";

/** Opens the AI/Agent settings section, reusing a settings tab in this window. */
function openAiSettings(tabs: TabInfo[]) {
  const open = tabs.find((tab) => tab.url.startsWith("ce://settings"));
  if (!open) {
    void createTab(AI_SETTINGS_URL);
    return;
  }
  void activateTab(open.id).then(() => navigate(open.id, AI_SETTINGS_URL));
}

/** Opens the full agent chat page on the current chat, reusing an agent tab when possible. */
function openAgentPage(tabs: TabInfo[], runId: number | null) {
  const url = runId != null ? `${AGENT_PAGE_URL}?run=${runId}` : AGENT_PAGE_URL;
  const open = tabs.find((tab) => tab.url === AGENT_PAGE_URL || tab.url.startsWith("ce://agent?") || tab.url.startsWith(`${AGENT_PAGE_URL}?`));
  if (!open) {
    void createTab(url);
    return;
  }
  void activateTab(open.id).then(() => navigate(open.id, url));
}

type Props = {
  tabs: TabInfo[];
  view: AgentPanelView;
  runCount: number;
  onView: (view: AgentPanelView) => void;
  onNewTask: () => void;
  autonomy: AgentAutonomy;
  /** Says whether the autonomy applies to the run on show or to the next task. */
  autonomyFor: "run" | "next";
  onAutonomy: (autonomy: AgentAutonomy) => void;
  access: AgentAccess;
  onAccess: (access: AgentAccess) => void;
  currentSite: string;
  accessBlocked: Partial<Record<AccessToggle, string>>;
  pinnedProfileId?: string;
  onPinDomainProfile?: (site: string, profileId: string | null) => void;
  /** Hide the history button when the page already shows a task list. */
  hideHistory?: boolean;
  /** Hide the open-page button when already on `ce://agent`. */
  hideOpenPage?: boolean;
  /** Full `ce://agent` page; adds top padding. The side panel keeps padding at 0. */
  page?: boolean;
  /** Opens `ce://agent` on this chat. Null opens a blank composer. */
  runId?: number | null;
  /** Whether the Mission Inspector workbench is currently shown. */
  inspectorOpen?: boolean;
  /** Toggles the Mission Inspector workbench. */
  onToggleInspector?: () => void;
  /** Number of helper runs spawned by the run on show; shows a badge on the Swarm button. */
  helperCount?: number;
};

/** Options bar: permissions, centered autonomy, and view/settings icons. */
export function AgentHeader({
  tabs,
  view,
  runCount,
  onView,
  onNewTask,
  autonomy,
  autonomyFor,
  onAutonomy,
  access,
  onAccess,
  currentSite,
  accessBlocked,
  pinnedProfileId,
  onPinDomainProfile,
  hideHistory = false,
  hideOpenPage = false,
  page = false,
  runId = null,
  inspectorOpen = false,
  onToggleInspector,
  helperCount = 0,
}: Props) {
  return (
    <div id="agent-header" className={cn("shrink-0 border-b border-zinc-800", page ? "pt-5" : "pt-0")}>
      <div
        id="agent-panel-options"
        className={cn(
          "flex flex-wrap items-center justify-between gap-1.5 px-3 py-2",
          page && "grid grid-cols-[1fr_auto_1fr] gap-2",
        )}
      >
        <div id="agent-panel-options-left" className="min-w-0 justify-self-start">
          <AgentPermissionsMenu
            id="agent-panel-chat-settings"
            access={access}
            onAccess={onAccess}
            autonomy={autonomy}
            onAutonomy={onAutonomy}
            pinnedProfileId={pinnedProfileId}
            onPinDomainProfile={onPinDomainProfile}
            scope={autonomyFor}
            currentSite={currentSite}
            blockedBySettings={accessBlocked}
          />
        </div>
        <AgentAutonomyPicker id="agent-panel-autonomy" value={autonomy} onChange={onAutonomy} />
        <div id="agent-panel-options-right" className="flex min-w-[110px] items-center justify-end gap-0.5">
          <IconButton id="agent-panel-memory" label="What the agent remembers" className="size-7" active={view === "memory"} onClick={() => onView(view === "memory" ? "run" : "memory")}>
            <Brain id="agent-panel-memory-icon" aria-hidden />
          </IconButton>
          <IconButton
            id="agent-panel-training"
            label="Training Studio (Skills, Dataset & DPO)"
            className="size-7"
            active={view === "training"}
            onClick={() => onView(view === "training" ? "run" : "training")}
          >
            <GraduationCap id="agent-panel-training-icon" aria-hidden />
          </IconButton>
          <IconButton
            id="agent-panel-diff"
            label={runCount >= 2 ? "Compare runs" : "Compare runs (need at least 2 runs)"}
            className="size-7"
            active={view === "diff"}
            disabled={runCount < 2}
            onClick={() => {
              if (runCount >= 2) {
                onView(view === "diff" ? "run" : "diff");
              }
            }}
          >
            <GitCompareArrows id="agent-panel-diff-icon" aria-hidden />
          </IconButton>
          {hideHistory ? null : (
            <IconButton
              id="agent-panel-history"
              label={`Tasks (${runCount})`}
              className="size-7"
              active={view === "runs"}
              disabled={runCount === 0}
              onClick={() => onView(view === "runs" ? "run" : "runs")}
            >
              <History id="agent-panel-history-icon" aria-hidden />
            </IconButton>
          )}
          <IconButton
            id="agent-panel-swarm"
            label={helperCount > 0 ? `Swarm command (${helperCount} helper${helperCount === 1 ? "" : "s"})` : "Swarm command"}
            className="relative size-7"
            active={view === "swarm"}
            onClick={() => onView(view === "swarm" ? "run" : "swarm")}
          >
            <Users id="agent-panel-swarm-icon" aria-hidden />
            {helperCount > 0 ? (
              <span
                id="agent-panel-swarm-badge"
                className="pointer-events-none absolute -right-0.5 -top-0.5 flex h-3.5 min-w-3.5 items-center justify-center rounded-full bg-sky-600 px-1 text-[9px] font-semibold leading-none tabular-nums text-white"
              >
                {helperCount > 99 ? "99+" : helperCount}
              </span>
            ) : null}
          </IconButton>
          <IconButton
            id="agent-panel-arena"
            label="Multi-model arena"
            className="size-7"
            active={view === "arena"}
            onClick={() => onView(view === "arena" ? "run" : "arena")}
          >
            <Columns2 id="agent-panel-arena-icon" aria-hidden />
          </IconButton>
          <IconButton id="agent-panel-new" label="New task" className="size-7" onClick={onNewTask}>
            <Plus id="agent-panel-new-icon" aria-hidden />
          </IconButton>
          {onToggleInspector ? (
            <IconButton
              id="agent-panel-inspector"
              label="Mission inspector (Plan, Sources, Flows, Telemetry)"
              className="size-7"
              active={inspectorOpen || view === "inspector"}
              onClick={onToggleInspector}
            >
              <PanelRight id="agent-panel-inspector-icon" aria-hidden />
            </IconButton>
          ) : null}
          <IconButton id="agent-panel-settings" label="AI/Agent settings" className="size-7" onClick={() => openAiSettings(tabs)}>
            <Settings id="agent-panel-settings-icon" aria-hidden />
          </IconButton>
          {hideOpenPage ? null : (
            <IconButton
              id="agent-panel-open-page"
              label={runId != null ? "Open this chat full page" : "Open agent page"}
              className="size-7"
              onClick={() => openAgentPage(tabs, runId)}
            >
              <ExternalLink id="agent-panel-open-page-icon" aria-hidden />
            </IconButton>
          )}
        </div>
      </div>
    </div>
  );
}
