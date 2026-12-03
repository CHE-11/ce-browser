import { useEffect, useState } from "react";
import { Check, Copy, Pencil, Play, Trash2 } from "lucide-react";
import { cn } from "@/lib/cn";
import { copyText } from "@/lib/browser-client";
import type { SavedCoupon, SavedGiftCard } from "@type/browser";
import { formatPrice } from "./format";
import { addedLabel } from "./wallet-format";

const CONFIRM_MS = 3000;
const COPIED_MS = 1500;

const iconButtonClass =
  "inline-flex size-6 shrink-0 items-center justify-center rounded text-zinc-400 hover:bg-zinc-800 hover:text-zinc-100 disabled:pointer-events-none disabled:opacity-35";

/** Deletes on the second click. The first click arms it for a few seconds. */
function DeleteButton({ id, label, onDelete }: { id: string; label: string; onDelete: () => void }) {
  const [armed, setArmed] = useState(false);

  useEffect(() => {
    if (!armed) {
      return;
    }
    const timer = window.setTimeout(() => setArmed(false), CONFIRM_MS);
    return () => window.clearTimeout(timer);
  }, [armed]);

  return armed ? (
    <button id={id} type="button" className="h-6 shrink-0 rounded px-1.5 text-[11px] font-medium text-red-300 hover:bg-red-950" onClick={onDelete}>
      Delete?
    </button>
  ) : (
    <button id={id} type="button" className={iconButtonClass} aria-label={label} title={label} onClick={() => setArmed(true)}>
      <Trash2 id={`${id}-icon`} className="size-3.5" aria-hidden />
    </button>
  );
}

/** Copies `text` through the browser, which works even when this page does not have focus. */
export function CopyButton({ id, text, label }: { id: string; text: string; label: string }) {
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    if (!copied) {
      return;
    }
    const timer = window.setTimeout(() => setCopied(false), COPIED_MS);
    return () => window.clearTimeout(timer);
  }, [copied]);

  return (
    <button
      id={id}
      type="button"
      className={iconButtonClass}
      aria-label={copied ? "Copied" : label}
      title={copied ? "Copied" : label}
      onClick={() => void copyText(text).then(() => setCopied(true))}
    >
      {copied ? <Check id={`${id}-done`} className="size-3.5 text-emerald-400" aria-hidden /> : <Copy id={`${id}-icon`} className="size-3.5" aria-hidden />}
    </button>
  );
}

export function SavedCouponRow({
  id,
  coupon,
  host,
  canTry,
  trying,
  result,
  onTry,
  onEdit,
  onDelete,
}: {
  id: string;
  coupon: SavedCoupon;
  /** Site of the open page. A coupon saved for a parent site names its site. */
  host: string;
  /** The page has a coupon field and nothing else is being tried. */
  canTry: boolean;
  trying: boolean;
  /** Outcome of the last try of this code on the page. */
  result: string;
  onTry: () => void;
  onEdit: () => void;
  onDelete: () => void;
}) {
  return (
    <li id={id} className={cn("rounded-md bg-zinc-900 px-2 py-1.5", trying && "ring-1 ring-sky-500")}>
      <div id={`${id}-row`} className="flex items-center gap-1">
        <span id={`${id}-code`} className="min-w-0 flex-1 truncate font-mono text-sm text-zinc-100" title={coupon.code}>
          {coupon.code}
        </span>
        <CopyButton id={`${id}-copy`} text={coupon.code} label={`Copy ${coupon.code}`} />
        <button
          id={`${id}-try`}
          type="button"
          className={iconButtonClass}
          disabled={!canTry}
          aria-label="Try on this page"
          title={canTry ? "Try on this page" : "Open the cart or checkout page to try this code"}
          onClick={onTry}
        >
          <Play id={`${id}-try-icon`} className="size-3.5" aria-hidden />
        </button>
        <button id={`${id}-edit`} type="button" className={iconButtonClass} aria-label="Edit coupon" title="Edit coupon" onClick={onEdit}>
          <Pencil id={`${id}-edit-icon`} className="size-3.5" aria-hidden />
        </button>
        <DeleteButton id={`${id}-delete`} label="Delete coupon" onDelete={onDelete} />
      </div>
      {coupon.notes ? (
        <p id={`${id}-notes`} className="line-clamp-2 whitespace-pre-wrap text-xs text-zinc-300" title={coupon.notes}>
          {coupon.notes}
        </p>
      ) : null}
      <p id={`${id}-meta`} className="text-[11px] text-zinc-500">
        {[addedLabel(coupon.addedAt), coupon.domain !== host ? coupon.domain : ""].filter(Boolean).join(" · ")}
        {trying ? " · Trying…" : result ? ` · ${result}` : ""}
      </p>
    </li>
  );
}

export function SavedGiftCardRow({
  id,
  card,
  host,
  onEdit,
  onDelete,
}: {
  id: string;
  card: SavedGiftCard;
  host: string;
  onEdit: () => void;
  onDelete: () => void;
}) {
  return (
    <li id={id} className="rounded-md bg-zinc-900 px-2 py-1.5">
      <div id={`${id}-row`} className="flex items-center gap-1">
        <span id={`${id}-amount`} className="min-w-0 flex-1 truncate text-sm font-medium text-emerald-300">
          {formatPrice(card.amount, card.currency)}
        </span>
        <button id={`${id}-edit`} type="button" className={iconButtonClass} aria-label="Edit gift card" title="Edit gift card" onClick={onEdit}>
          <Pencil id={`${id}-edit-icon`} className="size-3.5" aria-hidden />
        </button>
        <DeleteButton id={`${id}-delete`} label="Delete gift card" onDelete={onDelete} />
      </div>
      {card.notes ? (
        <p id={`${id}-notes`} className="line-clamp-2 whitespace-pre-wrap text-xs text-zinc-300" title={card.notes}>
          {card.notes}
        </p>
      ) : null}
      <p id={`${id}-meta`} className="text-[11px] text-zinc-500">
        {[addedLabel(card.addedAt), card.domain !== host ? card.domain : ""].filter(Boolean).join(" · ")}
      </p>
    </li>
  );
}
