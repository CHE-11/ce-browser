import { useState } from "react";
import { Crosshair, ImageOff } from "lucide-react";
import { IconButton } from "@/components/IconButton";
import { createTab } from "@/lib/browser-client";
import { cn } from "@/lib/cn";
import type { Dupe, ShoppingDupes } from "@type/browser";
import { absoluteImage, formatPrice, hostOf } from "./format";

function DupeImage({ id, dupe }: { id: string; dupe: Dupe }) {
  const [failed, setFailed] = useState(false);
  if (!dupe.imageUrl || failed) {
    return (
      <div id={id} className="flex aspect-square w-full items-center justify-center rounded bg-zinc-800 text-zinc-600">
        <ImageOff id={`${id}-none`} aria-hidden className="size-6" />
      </div>
    );
  }
  return (
    <img
      id={id}
      src={absoluteImage(dupe.imageUrl, dupe.url)}
      alt={dupe.title}
      loading="lazy"
      className="aspect-square w-full rounded bg-white object-contain p-1"
      onError={() => setFailed(true)}
    />
  );
}

/** How a dupe's price compares with the product on the page, such as `$120.00 less`. */
function difference(dupe: Dupe, current: number | undefined, currency: string) {
  if (dupe.price === null || !current) {
    return "";
  }
  const gap = dupe.price - current;
  if (Math.abs(gap) < 0.01) {
    return "same price";
  }
  return `${formatPrice(Math.abs(gap), currency)} ${gap < 0 ? "less" : "more"}`;
}

/** Similar products from other brands, as image cards with their prices. */
export function DupeList({ id, result, onTrack }: { id: string; result: ShoppingDupes; onTrack?: (url: string) => void }) {
  const current = result.product?.price;
  const currency = result.product?.currency || "";
  const cheaper = result.dupes.filter((dupe) => dupe.cheaper).length;
  return (
    <section id={id} className="flex flex-col gap-2">
      <h3 id={`${id}-title`} className="text-xs font-semibold uppercase tracking-wide text-zinc-500">
        Similar products{current ? ` · ${cheaper} cheaper than ${formatPrice(current, currency)}` : ""}
      </h3>
      {result.summary ? (
        <p id={`${id}-summary`} className="whitespace-pre-wrap text-sm text-zinc-200">
          {result.summary}
        </p>
      ) : !result.aiAvailable ? (
        <p id={`${id}-ai-hint`} className="text-xs text-zinc-500">
          Add an AI provider in Settings for better dupe picks and summaries.
        </p>
      ) : null}
      {result.searchNote ? (
        <p id={`${id}-search-note`} className="text-xs text-zinc-500">
          {result.searchNote}
        </p>
      ) : null}
      {result.dupes.length === 0 ? (
        <p id={`${id}-empty`} className="text-sm text-zinc-500">
          No similar product with a price was found.
        </p>
      ) : (
        <ul id={`${id}-grid`} className="grid grid-cols-2 gap-2">
          {result.dupes.map((dupe, index) => {
            const dupeCurrency = dupe.currency || currency;
            const gap = difference(dupe, current, dupeCurrency);
            return (
              <li id={`${id}-item-${index}`} key={dupe.url} className="relative flex flex-col rounded-md bg-zinc-900">
                <button
                  id={`${id}-open-${index}`}
                  type="button"
                  className="flex flex-1 flex-col gap-1.5 rounded-md p-2 text-left hover:bg-zinc-800/70"
                  title={dupe.title}
                  onClick={() => void createTab(dupe.url)}
                >
                  <DupeImage id={`${id}-image-${index}`} dupe={dupe} />
                  <span id={`${id}-name-${index}`} className="line-clamp-2 text-xs text-zinc-100">
                    {dupe.title || hostOf(dupe.url)}
                  </span>
                  <span id={`${id}-store-${index}`} className="truncate text-[11px] text-zinc-500">
                    {dupe.store || hostOf(dupe.url)}
                    {dupe.shipping ? ` · ${dupe.shipping}` : ""}
                  </span>
                  <span id={`${id}-price-row-${index}`} className="flex items-baseline justify-between gap-1">
                    <span id={`${id}-price-${index}`} className={cn("text-sm font-medium", dupe.cheaper ? "text-emerald-300" : "text-zinc-100")}>
                      {formatPrice(dupe.price, dupeCurrency)}
                    </span>
                    {gap ? (
                      <span id={`${id}-gap-${index}`} className={cn("truncate text-[11px]", dupe.cheaper ? "text-emerald-400" : "text-zinc-500")}>
                        {gap}
                      </span>
                    ) : null}
                  </span>
                  <span id={`${id}-note-${index}`} className="line-clamp-2 text-[11px] text-zinc-400">
                    {dupe.note || `${dupe.similarity}% name match`}
                  </span>
                </button>
                {onTrack ? (
                  <IconButton
                    id={`${id}-track-${index}`}
                    label="Track"
                    className="absolute right-3 top-3 size-6 bg-zinc-900/80 text-zinc-400"
                    onClick={() => onTrack(dupe.url)}
                  >
                    <Crosshair id={`${id}-track-icon-${index}`} aria-hidden />
                  </IconButton>
                ) : null}
              </li>
            );
          })}
        </ul>
      )}
      <p id={`${id}-note`} className="text-[11px] text-zinc-500">
        Dupes are matched from web search results. Check the details before you buy.
      </p>
    </section>
  );
}
