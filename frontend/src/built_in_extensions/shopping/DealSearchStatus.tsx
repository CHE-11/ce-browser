import { Loader2 } from "lucide-react";
import { cn } from "@/lib/cn";
import type { DealSearchProgress } from "@type/browser";
import { StepList } from "./CouponSearchStatus";
import { formatPrice } from "./format";

function summaryOf(log: DealSearchProgress[]) {
  const searches = log.filter((entry) => entry.stage === "searching").length;
  const pages = log.filter((entry) => entry.stage === "reading" && entry.outcome !== "blocked").length;
  const blocked = log.filter((entry) => entry.outcome === "blocked").length;
  const parts = [`${searches} ${searches === 1 ? "search" : "searches"}`, `${pages} store ${pages === 1 ? "page" : "pages"} read`];
  if (blocked > 0) {
    parts.push(`${blocked} blocked`);
  }
  return parts.join(" · ");
}

function countsOf(progress: DealSearchProgress | null) {
  if (!progress) {
    return "Looking up this product";
  }
  const dupes = progress.kind === "dupes";
  const found = dupes
    ? `${progress.prices} similar ${progress.prices === 1 ? "product" : "products"}`
    : `${progress.prices} ${progress.prices === 1 ? "price" : "prices"} confirmed`;
  const parts = [`${progress.results} results`, found];
  if (progress.lower > 0) {
    parts.push(`${progress.lower} ${dupes ? "cheaper" : "lower"}`);
  }
  if (progress.bestPrice !== null) {
    parts.push(`best ${formatPrice(progress.bestPrice, progress.currency)}`);
  }
  return parts.join(" · ");
}

/** Live steps of a Compare Prices or Find Dupes search, then a collapsed record of where it looked. */
export function DealSearchStatus({
  id,
  live,
  progress,
  log,
}: {
  id: string;
  /** The search is still running. */
  live: boolean;
  progress: DealSearchProgress | null;
  log: DealSearchProgress[];
}) {
  if (!live) {
    if (log.length === 0) {
      return null;
    }
    return (
      <details id={id} className="rounded-md border border-zinc-800 px-2 py-1">
        <summary id={`${id}-summary`} className="cursor-pointer text-[11px] text-zinc-500 hover:text-zinc-300">
          Where it looked: {summaryOf(log)}
        </summary>
        <div id={`${id}-body`} className="mt-1">
          <StepList id={`${id}-steps`} log={log} />
        </div>
      </details>
    );
  }

  const steps = Math.max(progress?.steps ?? 0, 1);
  const percent = Math.min(100, Math.round(((progress?.step ?? 0) / steps) * 100));
  return (
    <section id={id} className="flex flex-col gap-2 rounded-md border border-zinc-800 bg-zinc-900/60 px-2 py-2" aria-live="polite">
      <div id={`${id}-head`} className="flex items-center gap-2">
        <Loader2 id={`${id}-spinner`} aria-hidden className="size-3.5 shrink-0 animate-spin text-sky-400" />
        <p id={`${id}-message`} className="min-w-0 flex-1 truncate text-xs text-zinc-200" title={progress?.message}>
          {progress?.message || (progress?.kind === "dupes" ? "Starting the dupe search" : "Starting the price search")}
        </p>
      </div>
      <div id={`${id}-bar`} className="h-1 w-full overflow-hidden rounded bg-zinc-800">
        <div id={`${id}-bar-fill`} className="h-full bg-sky-500 transition-[width]" style={{ width: `${percent}%` }} />
      </div>
      <p id={`${id}-counts`} className={cn("text-[11px]", progress && progress.lower > 0 ? "text-emerald-300" : "text-zinc-500")}>
        {countsOf(progress)}
      </p>
      {log.length > 0 ? <StepList id={`${id}-steps`} log={log} /> : null}
    </section>
  );
}
