import { useState, type FormEvent } from "react";
import { Bot, Globe, GraduationCap, KeyRound, Play, ShieldCheck, Trash2, X } from "lucide-react";
import type { AgentAccess, AgentAutonomy, TabInfo } from "@type/browser";
import { Button } from "@/components/Button";
import { EmptyState } from "@/components/EmptyState";
import { FavIcon } from "@/components/FavIcon";
import { IconButton } from "@/components/IconButton";
import { autonomyLabel } from "@/lib/agent-autonomy";
import { cn } from "@/lib/cn";
import { focusRing } from "@/lib/focus-ring";
import { hostOf } from "@/lib/format";
import { AgentAutonomyPicker } from "./AgentAutonomyPicker";
import {
  deletePromptTemplate,
  loadSavedPrompts,
  savePromptTemplate,
  type PromptTemplate,
} from "./agent-prompt-library";
import { inputClassName } from "./agent-styles";

type Props = {
  id: string;
  page?: boolean;
  activeTab: TabInfo | null;
  access: AgentAccess;
  autonomy: AgentAutonomy;
  aiBlocked: boolean;
  onAccess: (next: AgentAccess) => void;
  onAutonomy: (level: AgentAutonomy) => void;
  onPrefill: (prompt: string) => void;
  onLaunch: (prompt: string, options?: { autonomy?: AgentAutonomy; access?: AgentAccess }) => void;
  onStartTeach?: (goal?: string) => void;
};

function tabDomain(url: string) {
  const host = hostOf(url);
  return host.replace(/^www\./, "");
}

type TemplateCardProps = {
  cardId: string;
  item: PromptTemplate;
  onPrefill: (prompt: string) => void;
  onLaunch: (prompt: string, options?: { autonomy?: AgentAutonomy; access?: AgentAccess }) => void;
  onDelete?: (id: string) => void;
};

function TemplateCard({ cardId, item, onPrefill, onLaunch, onDelete }: TemplateCardProps) {
  return (
    <article
      id={cardId}
      className="flex flex-col gap-1.5 rounded-lg bg-zinc-900/70 p-3 ring-1 ring-zinc-800 transition-colors hover:ring-zinc-700"
    >
      <div id={`${cardId}-header`} className="flex items-start justify-between gap-2">
        <div id={`${cardId}-heading`} className="flex min-w-0 flex-1 items-center gap-1.5 pt-0.5">
          <h3 id={`${cardId}-title`} className="truncate text-xs font-semibold text-zinc-100">
            {item.title}
          </h3>
          {item.autonomy ? (
            <span
              id={`${cardId}-autonomy`}
              className="inline-flex shrink-0 items-center rounded bg-zinc-800/80 px-1.5 py-0.5 text-[10px] text-zinc-400 ring-1 ring-zinc-700/80"
            >
              {autonomyLabel(item.autonomy)}
            </span>
          ) : null}
        </div>
        <div id={`${cardId}-actions`} className="flex shrink-0 items-center gap-1.5">
          <Button id={`${cardId}-fill`} size="xs" variant="secondary" onClick={() => onPrefill(item.prompt)}>
            Fill
          </Button>
          <Button
            id={`${cardId}-run`}
            size="xs"
            variant="primary"
            onClick={() => onLaunch(item.prompt, item.autonomy ? { autonomy: item.autonomy } : undefined)}
          >
            <Play id={`${cardId}-run-icon`} className="size-3" aria-hidden />
            Run
          </Button>
          {onDelete ? (
            <IconButton
              id={`${cardId}-delete`}
              label={`Delete ${item.title}`}
              className="size-6 text-zinc-500 hover:bg-red-950/60 hover:text-red-400"
              onClick={() => onDelete(item.id)}
            >
              <Trash2 id={`${cardId}-delete-icon`} aria-hidden />
            </IconButton>
          ) : null}
        </div>
      </div>
      <p id={`${cardId}-desc`} className="line-clamp-2 text-[11px] leading-relaxed text-zinc-400">
        {item.description || item.prompt}
      </p>
    </article>
  );
}

/** Mission Launchpad: active tab context and saved custom prompts. */
export function AgentLaunchpad({
  id,
  page = false,
  activeTab,
  access,
  autonomy,
  aiBlocked,
  onAccess,
  onAutonomy,
  onPrefill,
  onLaunch,
  onStartTeach,
}: Props) {
  const [savedPrompts, setSavedPrompts] = useState<PromptTemplate[]>(() => loadSavedPrompts());
  const [showForm, setShowForm] = useState(false);
  const [draftTitle, setDraftTitle] = useState("");
  const [draftPrompt, setDraftPrompt] = useState("");
  const [draftAutonomy, setDraftAutonomy] = useState<"" | AgentAutonomy>("");

  if (aiBlocked) {
    return (
      <section id={id} aria-label="Mission launchpad" className={cn("bg-zinc-950 py-6", page && "mx-auto w-full max-w-[968px]")}>
        <EmptyState
          id={`${id}-blocked`}
          icon={Bot}
          title="Not allowed on this site."
          hint="The agent won't take questions or screenshots of this page."
        />
      </section>
    );
  }

  const domain = activeTab?.url ? tabDomain(activeTab.url) : "";
  const isSiteScoped = access.sites === "site";
  const canTeach = Boolean(onStartTeach && activeTab && /^(https?:|file:)/i.test(activeTab.url) && !aiBlocked);

  const handleSaveTemplate = (event: FormEvent) => {
    event.preventDefault();
    const title = draftTitle.trim();
    const prompt = draftPrompt.trim();
    if (!title || !prompt) {
      return;
    }
    const next = savePromptTemplate({
      title,
      category: "Custom",
      prompt,
      description: "",
      ...(draftAutonomy ? { autonomy: draftAutonomy } : {}),
    });
    setSavedPrompts(next);
    setDraftTitle("");
    setDraftPrompt("");
    setDraftAutonomy("");
    setShowForm(false);
  };

  const handleDeleteTemplate = (templateId: string) => {
    setSavedPrompts(deletePromptTemplate(templateId));
  };

  return (
    <section
      id={id}
      aria-label="Mission launchpad"
      className={cn("flex flex-col gap-4 bg-zinc-950 py-3", page && "mx-auto w-full max-w-[968px] py-5")}
    >
      {/* Active Tab Context Card */}
      <div
        id={`${id}-context`}
        className="flex flex-col gap-3 rounded-lg bg-zinc-900/70 p-3 ring-1 ring-zinc-800"
      >
        <div id={`${id}-context-top`} className="flex flex-wrap items-center justify-between gap-2">
          <div id={`${id}-context-tab`} className="flex min-w-0 flex-1 items-center gap-2.5">
            <span
              id={`${id}-context-favicon-wrap`}
              className="inline-flex size-7 shrink-0 items-center justify-center rounded-md bg-zinc-950 ring-1 ring-zinc-800"
            >
              {activeTab ? (
                <FavIcon id={`${id}-context-favicon`} url={activeTab.url} src={activeTab.favicon} className="size-4" />
              ) : (
                <Globe id={`${id}-context-favicon-fallback`} className="size-4 text-zinc-500" aria-hidden />
              )}
            </span>
            <div id={`${id}-context-info`} className="min-w-0 flex-1">
              <p id={`${id}-context-title`} className="truncate text-xs font-semibold text-zinc-100">
                {activeTab ? activeTab.title || activeTab.url : "No active tab"}
              </p>
              <p id={`${id}-context-domain`} className="truncate text-[11px] text-zinc-400">
                {domain || "Browser-wide context"}
              </p>
            </div>
          </div>
          <AgentAutonomyPicker id={`${id}-autonomy`} value={autonomy} onChange={onAutonomy} />
        </div>

        <div id={`${id}-context-pills`} className="flex flex-wrap items-center gap-1.5">
          <div
            id={`${id}-sites-group`}
            role="radiogroup"
            aria-label="Site scope"
            className="inline-flex rounded-md bg-zinc-950 p-0.5 ring-1 ring-zinc-800"
          >
            <button
              id={`${id}-scope-site`}
              type="button"
              role="radio"
              aria-checked={isSiteScoped}
              className={cn(
                "inline-flex h-6 items-center gap-1 rounded px-2 text-[11px] font-medium transition-colors",
                focusRing,
                isSiteScoped ? "bg-sky-500/15 text-sky-400" : "text-zinc-400 hover:text-zinc-200",
              )}
              onClick={() => onAccess({ ...access, sites: "site", site: access.site })}
            >
              <ShieldCheck id={`${id}-scope-site-icon`} className="size-3" aria-hidden />
              This site
            </button>
            <button
              id={`${id}-scope-browser`}
              type="button"
              role="radio"
              aria-checked={!isSiteScoped}
              className={cn(
                "inline-flex h-6 items-center gap-1 rounded px-2 text-[11px] font-medium transition-colors",
                focusRing,
                !isSiteScoped ? "bg-sky-500/15 text-sky-400" : "text-zinc-400 hover:text-zinc-200",
              )}
              onClick={() => onAccess({ ...access, sites: "browser", site: "" })}
            >
              <Globe id={`${id}-scope-browser-icon`} className="size-3" aria-hidden />
              Whole browser
            </button>
          </div>

          <button
            id={`${id}-autofill-pill`}
            type="button"
            aria-pressed={access.passwordAutofill}
            className={cn(
              "inline-flex h-7 items-center gap-1.5 rounded-md px-2.5 text-[11px] font-medium ring-1 transition-colors",
              focusRing,
              access.passwordAutofill
                ? "bg-sky-500/15 text-sky-400 ring-sky-500/40"
                : "bg-zinc-950 text-zinc-400 ring-zinc-800 hover:text-zinc-200",
            )}
            onClick={() => onAccess({ ...access, passwordAutofill: !access.passwordAutofill })}
          >
            <KeyRound id={`${id}-autofill-pill-icon`} className="size-3" aria-hidden />
            Password autofill
          </button>

          {onStartTeach ? (
            <button
              id={`${id}-teach-button`}
              type="button"
              disabled={!canTeach}
              title={canTeach ? "Record your actions in this tab to teach the agent" : "Open a web page to teach the agent"}
              className={cn(
                "inline-flex h-7 items-center gap-1.5 rounded-md px-2.5 text-[11px] font-medium ring-1 transition-colors disabled:cursor-not-allowed disabled:opacity-40",
                focusRing,
                "bg-zinc-950 text-zinc-300 ring-zinc-800 hover:bg-zinc-800/80 hover:text-sky-300",
              )}
              onClick={() => {
                if (canTeach) {
                  onStartTeach();
                }
              }}
            >
              <GraduationCap id={`${id}-teach-button-icon`} className="size-3 text-sky-400" aria-hidden />
              Teach Agent
            </button>
          ) : null}
        </div>
      </div>

      {/* Custom Saved Prompts */}
      <div id={`${id}-custom`} className="flex flex-col gap-2.5">
        <div id={`${id}-custom-header`} className="flex items-center justify-between gap-2">
          <div id={`${id}-custom-heading`} className="flex items-center gap-1.5">
            <h2 id={`${id}-custom-title`} className="text-xs font-semibold text-zinc-200">
              Custom Saved Prompts
            </h2>
            <span id={`${id}-custom-count`} className="text-[11px] text-zinc-500">
              {savedPrompts.length}
            </span>
          </div>
          <Button
            id={`${id}-custom-toggle`}
            size="xs"
            variant={showForm ? "ghost" : "secondary"}
            onClick={() => setShowForm((open) => !open)}
          >
            {showForm ? (
              <>
                <X id={`${id}-custom-toggle-close-icon`} className="size-3" aria-hidden />
                Close
              </>
            ) : (
              "+ Save template"
            )}
          </Button>
        </div>

        {showForm ? (
          <form
            id={`${id}-custom-form`}
            onSubmit={handleSaveTemplate}
            className="flex flex-col gap-2 rounded-lg bg-zinc-900/70 p-3 ring-1 ring-zinc-800"
          >
            <input
              id={`${id}-custom-form-title`}
              type="text"
              className={cn(inputClassName, "h-8 text-xs")}
              placeholder="Template title (e.g. Daily PR Triage)"
              value={draftTitle}
              onChange={(event) => setDraftTitle(event.target.value)}
            />
            <textarea
              id={`${id}-custom-form-prompt`}
              rows={3}
              className={cn(inputClassName, "min-h-16 resize-y text-xs")}
              placeholder="Prompt instructions for the agent…"
              value={draftPrompt}
              onChange={(event) => setDraftPrompt(event.target.value)}
            />
            <div id={`${id}-custom-form-row`} className="flex flex-wrap items-center justify-between gap-2">
              <select
                id={`${id}-custom-form-autonomy`}
                aria-label="Optional autonomy"
                className={cn(inputClassName, "h-7 w-40 py-1 text-xs")}
                value={draftAutonomy}
                onChange={(event) => setDraftAutonomy(event.target.value as "" | AgentAutonomy)}
              >
                <option id={`${id}-custom-form-autonomy-default`} value="">
                  Default autonomy
                </option>
                <option id={`${id}-custom-form-autonomy-ask`} value="ask">
                  Ask
                </option>
                <option id={`${id}-custom-form-autonomy-auto`} value="auto">
                  Auto
                </option>
                <option id={`${id}-custom-form-autonomy-full`} value="full">
                  Full auto
                </option>
              </select>
              <div id={`${id}-custom-form-actions`} className="flex items-center gap-1.5">
                <Button
                  id={`${id}-custom-form-cancel`}
                  size="xs"
                  variant="ghost"
                  onClick={() => {
                    setShowForm(false);
                    setDraftTitle("");
                    setDraftPrompt("");
                    setDraftAutonomy("");
                  }}
                >
                  Cancel
                </Button>
                <Button
                  id={`${id}-custom-form-save`}
                  type="submit"
                  size="xs"
                  variant="primary"
                  disabled={!draftTitle.trim() || !draftPrompt.trim()}
                >
                  Save
                </Button>
              </div>
            </div>
          </form>
        ) : null}

        {savedPrompts.length > 0 ? (
          <div
            id={`${id}-custom-grid`}
            className={cn("grid gap-2.5", page ? "grid-cols-1 sm:grid-cols-2 lg:grid-cols-3" : "grid-cols-1")}
          >
            {savedPrompts.map((item) => (
              <TemplateCard
                key={item.id}
                cardId={`${id}-custom-card-${item.id}`}
                item={item}
                onPrefill={onPrefill}
                onLaunch={onLaunch}
                onDelete={handleDeleteTemplate}
              />
            ))}
          </div>
        ) : (
          <p
            id={`${id}-custom-empty`}
            className="rounded-lg bg-zinc-900/70 px-3 py-3 text-xs text-zinc-500 ring-1 ring-zinc-800"
          >
            Save recurring browser workflows here for one-click fill or launch.
          </p>
        )}
      </div>
    </section>
  );
}
