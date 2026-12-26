import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Archive, CloudUpload, FolderSync, LoaderCircle, TriangleAlert } from "lucide-react";
import type { ClosingDialogState, ClosingPhase } from "@type/browser";
import { Button } from "@/components/Button";
import { PopupFrame } from "@/components/PopupFrame";
import { closingDialogMeasured, dismissClosingDialog, getClosingState, onClosingState } from "@/lib/browser-client";
import { usePopupHost } from "@/lib/popup-host";

type ClosingDialogProps = {
  params: URLSearchParams;
};

const VALID_PHASES: readonly ClosingPhase[] = ["syncing", "backing-up", "copying-files", "error"];

function parsePhase(raw: string | null): ClosingPhase {
  return VALID_PHASES.find((phase) => phase === raw) ?? "syncing";
}

function fallbackState(params: URLSearchParams): ClosingDialogState {
  const phase = parsePhase(params.get("phase"));
  const problem = params.get("problem");
  return {
    phase,
    problem: phase === "error" ? problem || "The sync folder could not be updated." : null,
    profileTitle: params.get("profile") || "ce-browser",
  };
}

function stageLabel(phase: ClosingPhase) {
  switch (phase) {
    case "syncing":
      return "Updating the sync folder…";
    case "backing-up":
      return "Creating profile backup…";
    case "copying-files":
      return "Copying images and recordings…";
    case "error":
      return "Your profiles are still saved on this computer.";
  }
}

function stageDetail(phase: ClosingPhase) {
  switch (phase) {
    case "copying-files":
      return "The first backup copies all images, extensions, and recordings, so it takes longer. Anything left over continues on the next close.";
    default:
      return "Updating the sync folder and saving a backup. The first backup copies all images and recordings, so it takes longer. Your changes are already saved on this computer.";
  }
}

function StageIcon({ phase }: { phase: ClosingPhase }) {
  switch (phase) {
    case "syncing":
      return <CloudUpload id="closing-dialog-icon" className="size-4" aria-hidden />;
    case "backing-up":
      return <Archive id="closing-dialog-icon" className="size-4" aria-hidden />;
    case "copying-files":
      return <FolderSync id="closing-dialog-icon" className="size-4" aria-hidden />;
    case "error":
      return <TriangleAlert id="closing-dialog-icon" className="size-4" aria-hidden />;
  }
}

/** Shown while flushing sync and saving a backup before the last browser window closes. */
export function ClosingDialog({ params }: ClosingDialogProps) {
  const host = usePopupHost();
  const [state, setState] = useState<ClosingDialogState>(() => fallbackState(params));
  const [loaded, setLoaded] = useState(false);
  const [closingNow, setClosingNow] = useState(false);
  const cardRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let active = true;
    void getClosingState()
      .then((current) => {
        if (!active) {
          return;
        }
        if (current) {
          setState(current);
          setClosingNow(false);
        }
        setLoaded(true);
      })
      .catch(() => {
        if (active) {
          setLoaded(true);
        }
      });
    const unlisten = onClosingState((next) => {
      if (!active) {
        return;
      }
      setState(next);
      setClosingNow(false);
      setLoaded(true);
    });
    return () => {
      active = false;
      void unlisten.then((stop) => stop());
    };
  }, []);

  const isError = state.phase === "error";

  const dismiss = () => {
    if (closingNow) {
      return;
    }
    setClosingNow(true);
    void dismissClosingDialog().catch(() => {
      setClosingNow(false);
    });
  };

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        if (isError) {
          dismiss();
        }
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [isError, closingNow]);

  // When hosted in a standalone window (no PopupHost), report natural size so the window hugs it.
  useLayoutEffect(() => {
    if (host !== null || !loaded) {
      return;
    }
    const card = cardRef.current;
    if (!card) {
      return;
    }
    let reported = "";
    const measure = () => {
      const box = card.getBoundingClientRect();
      const width = Math.ceil(box.width);
      const height = Math.ceil(box.height);
      if (width < 1 || height < 1) {
        return;
      }
      const key = `${width}x${height}`;
      if (key === reported) {
        return;
      }
      reported = key;
      void closingDialogMeasured(width, height).catch(() => undefined);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(card);
    return () => observer.disconnect();
  }, [host, loaded, state.phase, state.problem]);

  const title = isError ? "The backup couldn't be saved" : "Saving your profiles…";
  const subtitle = stageLabel(state.phase);

  return (
    <PopupFrame id="closing-dialog" width={420} ready={loaded} role="dialog" labelledBy="closing-dialog-title">
      <div
        id="closing-dialog-body"
        ref={cardRef}
        aria-describedby={isError ? "closing-dialog-error" : "closing-dialog-detail"}
        className="flex flex-col gap-3.5 p-5"
      >
        <div id="closing-dialog-header" data-tauri-drag-region className="flex items-start gap-3 select-none">
          <div
            id="closing-dialog-badge"
            data-tauri-drag-region
            className={
              isError
                ? "flex size-9 shrink-0 items-center justify-center rounded-lg border border-amber-900 bg-amber-950 text-amber-400"
                : "flex size-9 shrink-0 items-center justify-center rounded-lg border border-zinc-800 bg-zinc-950 text-sky-400"
            }
          >
            <StageIcon phase={state.phase} />
          </div>
          <div id="closing-dialog-heading" data-tauri-drag-region className="min-w-0 flex-1">
            <h2 id="closing-dialog-title" data-tauri-drag-region className="text-sm font-semibold text-zinc-100">
              {title}
            </h2>
            <p
              id="closing-dialog-stage"
              data-tauri-drag-region
              className={isError ? "mt-0.5 text-xs text-zinc-400" : "mt-0.5 text-xs font-medium text-sky-400"}
            >
              {subtitle}
            </p>
          </div>
        </div>

        {isError ? (
          <div
            id="closing-dialog-error"
            className="rounded-md border border-red-900 bg-red-950 px-3 py-2 text-xs leading-relaxed text-red-300 break-words"
          >
            {state.problem || "The sync folder could not be updated."}
          </div>
        ) : (
          <>
            <div
              id="closing-dialog-progress"
              role="progressbar"
              aria-label={subtitle}
              className="h-1.5 w-full overflow-hidden rounded-full bg-zinc-800"
            >
              <div
                id="closing-dialog-progress-bar"
                className="h-full w-2/5 rounded-full bg-sky-500 motion-safe:animate-[closing-progress-sweep_1.4s_ease-in-out_infinite]"
              />
            </div>
            <p id="closing-dialog-detail" className="text-xs leading-relaxed text-zinc-400">
              {stageDetail(state.phase)}
            </p>
          </>
        )}

        <div id="closing-dialog-footer" className="flex items-center justify-between gap-3 border-t border-zinc-800 pt-3">
          <span id="closing-dialog-profile" className="min-w-0 truncate text-[11px] text-zinc-500">
            {state.profileTitle}
          </span>
          {isError ? (
            <Button id="closing-dialog-dismiss" size="sm" variant="primary" autoFocus disabled={closingNow} onClick={dismiss}>
              Close
            </Button>
          ) : (
            <Button id="closing-dialog-close-now" size="sm" variant="secondary" disabled={closingNow} onClick={dismiss}>
              {closingNow ? <LoaderCircle id="closing-dialog-close-spinner" className="size-3.5 animate-spin" aria-hidden /> : null}
              {closingNow ? "Closing…" : "Close now"}
            </Button>
          )}
        </div>
      </div>
    </PopupFrame>
  );
}
