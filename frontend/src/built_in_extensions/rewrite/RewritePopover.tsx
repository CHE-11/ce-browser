import { useState, type ReactNode } from "react";
import { Check, ClipboardPaste, Copy, LoaderCircle, PenLine, Pin, Send, Settings } from "lucide-react";
import { Button } from "@/components/Button";
import { PopupFrame } from "@/components/PopupFrame";
import { closePopup, setPopupPinned } from "@/lib/browser-client";
import { cn } from "@/lib/cn";
import { useTabs } from "@/lib/use-browser";
import { openAiSettings } from "../agent/AgentHeader";
import { PopoverHeader, Segmented } from "../PopoverParts";
import { FORMALITY_OPTIONS, FORMAT_OPTIONS } from "./presets";
import { RewriteModelPicker } from "./RewriteModelPicker";
import { capturable, readPopoverTab } from "../shared";
import { RewriteContextList } from "./RewriteContextList";
import { RewriteContextMenu } from "./RewriteContextMenu";
import { useRewrite } from "./use-rewrite";
import { useRewriteContext } from "./use-rewrite-context";

export function RewritePopover({ params }: { params: URLSearchParams }) {
  const { windowTabs } = useTabs();
  const tab = params.has("tab") ? readPopoverTab(params) : null;
  const pageTab = tab && capturable(tab.url) ? tab : null;
  const { presets, source, setSource, result, busy, error, copied, ready, clipboardChanged, choose, send: sendText, paste, copy } = useRewrite();
  const context = useRewriteContext(pageTab?.id ?? null);
  const [pinned, setPinned] = useState(false);

  const togglePin = () => {
    const next = !pinned;
    setPinned(next);
    void setPopupPinned(next).catch(() => setPinned(!next));
  };
  const canSend = !!source.trim() && !busy;
  const send = () => sendText(context.payload());

  const openSettings = () => {
    openAiSettings(windowTabs);
    void closePopup();
  };

  return (
    <PopupFrame id="rewrite-popover" width={480} maxHeight={680} ready={ready}>
      <PopoverHeader
        id="rewrite-header"
        icon={<PenLine aria-hidden />}
        title="Rewrite"
        subtitle={pinned ? "Pinned: stays open while you copy something else" : "Edit the text, pick a style, then send"}
        action={
          <button
            id="rewrite-pin"
            type="button"
            aria-pressed={pinned}
            aria-label={pinned ? "Unpin" : "Pin open"}
            title={pinned ? "Unpin: close when you click away" : "Pin: keep open while you find or copy something else"}
            className={cn(
              "inline-flex size-7 items-center justify-center rounded-md transition-colors",
              pinned ? "bg-sky-500/20 text-sky-300 hover:bg-sky-500/30" : "text-zinc-500 hover:bg-zinc-800 hover:text-zinc-100",
            )}
            onClick={togglePin}
          >
            <Pin id="rewrite-pin-icon" aria-hidden className={cn("size-4", pinned && "fill-current")} />
          </button>
        }
      />
      <div id="rewrite-body" className="flex flex-col gap-3 px-3 pb-3">
        <div id="rewrite-presets" className="flex flex-col gap-2">
          <PresetRow id="rewrite-formality-row" label="Tone">
            <Segmented
              id="rewrite-formality"
              label="Tone"
              value={presets.formality}
              options={FORMALITY_OPTIONS}
              onChange={(formality) => choose({ formality })}
            />
          </PresetRow>
          <PresetRow id="rewrite-format-row" label="Format">
            <Segmented id="rewrite-format" label="Format" value={presets.format} options={FORMAT_OPTIONS} onChange={(format) => choose({ format })} />
          </PresetRow>
          <PresetRow id="rewrite-model-row" label="Model">
            <RewriteModelPicker id="rewrite-model" value={presets.model} onChange={(model) => choose({ model })} />
          </PresetRow>
        </div>

        <section id="rewrite-context" className="flex flex-col gap-1.5">
          <RewriteContextMenu
            id="rewrite-context-menu"
            pageTitle={pageTab ? pageTab.title || pageTab.url : null}
            loading={context.loading}
            onNote={context.addNote}
            onPage={context.addPage}
          />
          {context.error ? (
            <p id="rewrite-context-error" className="text-xs text-amber-300">
              {context.error}
            </p>
          ) : null}
          <RewriteContextList
            id="rewrite-context-list"
            items={context.items}
            focusId={context.focusId}
            onChange={context.update}
            onRemove={context.remove}
          />
        </section>

        <section id="rewrite-source" className="flex flex-col gap-1">
          <div id="rewrite-source-head" className="flex items-center justify-between">
            <label id="rewrite-source-label" htmlFor="rewrite-source-input" className="text-[11px] font-medium tracking-wide text-zinc-500 uppercase">
              Original
            </label>
            <Button
              id="rewrite-paste"
              variant="ghost"
              size="xs"
              disabled={busy}
              className={cn(clipboardChanged && "text-sky-300")}
              onClick={paste}
              title="Replace with the text on your clipboard"
            >
              <ClipboardPaste id="rewrite-paste-icon" aria-hidden className="size-3.5" />
              {clipboardChanged ? "Paste new clipboard" : "Paste clipboard"}
            </Button>
          </div>
          <textarea
            id="rewrite-source-input"
            autoFocus
            rows={5}
            value={source}
            placeholder="Copy some text, or type it here."
            spellCheck
            className="max-h-60 min-h-20 w-full resize-y rounded-lg border border-zinc-700 bg-zinc-950 px-2.5 py-2 text-sm leading-relaxed text-zinc-100 outline-none placeholder:text-zinc-500 focus:border-sky-500"
            onChange={(event) => setSource(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
                event.preventDefault();
                send();
              }
            }}
          />
        </section>

        <Button id="rewrite-send" variant="primary" disabled={!canSend} onClick={send} title="Send to AI (Ctrl+Enter)">
          {busy ? (
            <LoaderCircle id="rewrite-send-busy-icon" aria-hidden className="size-4 animate-spin" />
          ) : (
            <Send id="rewrite-send-icon" aria-hidden className="size-4" />
          )}
          {busy ? "Rewriting…" : result ? "Send again" : "Send"}
        </Button>

        {busy || error || result ? (
          <section id="rewrite-result-box" aria-live="polite" aria-busy={busy} className="flex flex-col gap-2 rounded-lg border border-zinc-700 bg-zinc-950 px-3 py-2.5">
            {busy ? (
              <div id="rewrite-loading" className="flex flex-col gap-2 py-1">
                <span id="rewrite-loading-line-1" className="h-3 w-11/12 animate-pulse rounded bg-zinc-800" />
                <span id="rewrite-loading-line-2" className="h-3 w-4/5 animate-pulse rounded bg-zinc-800" />
                <span id="rewrite-loading-line-3" className="h-3 w-3/5 animate-pulse rounded bg-zinc-800" />
              </div>
            ) : error ? (
              <div id="rewrite-error" className="flex flex-col items-start gap-2">
                <p id="rewrite-error-text" className="text-sm text-amber-300">
                  {error.message}
                </p>
                {error.kind === "setup" ? (
                  <Button id="rewrite-open-settings" size="sm" onClick={openSettings}>
                    <Settings id="rewrite-open-settings-icon" aria-hidden className="size-3.5" />
                    Open AI settings
                  </Button>
                ) : null}
              </div>
            ) : (
              <>
                <p id="rewrite-result" className="max-h-64 overflow-y-auto whitespace-pre-wrap break-words text-sm leading-relaxed select-text">
                  {result}
                </p>
                <Button id="rewrite-copy" variant="primary" className="self-end" onClick={copy}>
                  {copied ? (
                    <Check id="rewrite-copy-done-icon" aria-hidden className="size-4" />
                  ) : (
                    <Copy id="rewrite-copy-icon" aria-hidden className="size-4" />
                  )}
                  {copied ? "Copied!" : "Copy"}
                </Button>
              </>
            )}
          </section>
        ) : null}
      </div>
    </PopupFrame>
  );
}

function PresetRow({ id, label, children }: { id: string; label: string; children: ReactNode }) {
  return (
    <div id={id} className="flex items-start gap-2">
      <span id={`${id}-label`} className="flex h-8 w-12 shrink-0 items-center text-xs text-zinc-500">
        {label}
      </span>
      <div id={`${id}-control`} className="min-w-0 flex-1">
        {children}
      </div>
    </div>
  );
}
