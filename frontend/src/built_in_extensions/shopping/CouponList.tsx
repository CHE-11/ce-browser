import { useState } from "react";
import { Bookmark, BookmarkCheck, Check, Copy } from "lucide-react";
import { cn } from "@/lib/cn";
import { createTab } from "@/lib/browser-client";
import type { Coupon, CouponSearch, CouponTryProgress } from "@type/browser";
import { CouponTryBox } from "./CouponTryBox";
import { formatPrice, hostOf } from "./format";
import { codesToTry, tryRunning } from "./use-coupons";

function couponStatus(coupon: Coupon) {
  if (coupon.worked) {
    return "worked";
  }
  if (coupon.accepted) {
    return "accepted";
  }
  if (coupon.failed) {
    return "failed";
  }
  return coupon.triedAt ? "tried" : "";
}

function originBadge(origin?: string) {
  if (origin === "store") {
    return { label: "Store page", className: "bg-emerald-950 text-emerald-300" };
  }
  if (origin === "community") {
    return { label: "Community", className: "bg-sky-950 text-sky-300" };
  }
  if (origin === "guess") {
    return { label: "Common guess", className: "bg-zinc-800 text-zinc-400" };
  }
  return null;
}

function siteCount(coupons: Coupon[]) {
  return new Set(coupons.map((coupon) => hostOf(coupon.source)).filter(Boolean)).size;
}

export function CouponList({
  id,
  search,
  progress,
  trying,
  fieldFound,
  canTry = true,
  onTryAll,
  onCancel,
  onMark,
  savedCodes = [],
  onSave,
  liveCoupons = [],
  busy = false,
  onTryCode,
}: {
  id: string;
  search: CouponSearch | null;
  progress: CouponTryProgress | null;
  trying: boolean;
  /** The page has a coupon field, so codes can be tried on it. */
  fieldFound: boolean;
  /** False when the codes are not for an open tab, which hides Try all codes. */
  canTry?: boolean;
  onTryAll: () => void;
  onCancel: () => void;
  onMark: (code: string, action: "tried" | "worked" | "failed") => void;
  /** Codes already saved for this site, compared without case. */
  savedCodes?: string[];
  /** Saves a code for this site. Without it, codes have no Save button. */
  onSave?: (code: string) => void;
  /** Live streamed coupons while search is still running. */
  liveCoupons?: Coupon[];
  /** True while coupon search is running. */
  busy?: boolean;
  /** Tests a single custom code on the page. */
  onTryCode?: (code: string) => void;
}) {
  const saved = new Set(savedCodes.map((code) => code.toLowerCase()));
  const [copied, setCopied] = useState("");
  const [hideFailed, setHideFailed] = useState(false);
  const [customCode, setCustomCode] = useState("");
  const running = trying || tryRunning(progress);
  const effectiveCoupons = liveCoupons.length > 0 ? liveCoupons : (search?.coupons ?? []);
  const hasFailed = effectiveCoupons.some((coupon) => coupon.failed);
  const visibleCoupons = hideFailed ? effectiveCoupons.filter((coupon) => !coupon.failed) : effectiveCoupons;
  const count = search ? codesToTry(search, savedCodes).length : effectiveCoupons.length;
  const sites = siteCount(effectiveCoupons);

  return (
    <div id={id} className="flex flex-col gap-2">
      {search && !search.aiAvailable ? (
        <p id={`${id}-ai-hint`} className="text-xs text-zinc-500">
          Add an AI provider in Settings for code descriptions.
        </p>
      ) : null}
      {search?.summary ? (
        <p id={`${id}-summary`} className="whitespace-pre-wrap text-sm text-zinc-200">
          {search.summary}
        </p>
      ) : null}

      {canTry && (search || running || progress) && !busy && liveCoupons.length === 0 ? (
        <CouponTryBox
          id={`${id}-try`}
          count={count}
          progress={progress}
          running={running}
          fieldFound={fieldFound}
          onTryAll={onTryAll}
          onCancel={onCancel}
        />
      ) : null}

      {canTry && fieldFound && onTryCode && !busy ? (
        <form
          id={`${id}-custom-form`}
          className="flex items-center gap-1.5"
          onSubmit={(event) => {
            event.preventDefault();
            const trimmed = customCode.trim();
            if (!trimmed || running) {
              return;
            }
            onTryCode(trimmed);
            setCustomCode("");
          }}
        >
          <input
            id={`${id}-custom-input`}
            type="text"
            value={customCode}
            disabled={running}
            onChange={(event) => setCustomCode(event.target.value)}
            placeholder="Try a custom code…"
            className="min-w-0 flex-1 rounded border border-zinc-800 bg-zinc-900 px-2 py-1 text-xs text-zinc-100 placeholder:text-zinc-500 focus:border-sky-500 focus:outline-none"
          />
          <button
            id={`${id}-custom-submit`}
            type="submit"
            disabled={running || !customCode.trim()}
            className="rounded border border-zinc-700 bg-zinc-800 px-2 py-1 text-xs text-zinc-200 hover:bg-zinc-700 disabled:opacity-40"
          >
            Try
          </button>
        </form>
      ) : null}

      <section id={`${id}-coupons`} className="flex flex-col gap-1">
        <div id={`${id}-coupons-header`} className="flex items-center justify-between gap-2">
          <h3 id={`${id}-coupons-title`} className="text-xs font-semibold uppercase tracking-wide text-zinc-500">
            {effectiveCoupons.length === 0
              ? "Coupons"
              : `${effectiveCoupons.length} ${effectiveCoupons.length === 1 ? "code" : "codes"}${
                  sites > 0 ? ` from ${sites} ${sites === 1 ? "site" : "sites"}` : ""
                }${busy ? " · searching…" : ""}`}
          </h3>
          {hasFailed ? (
            <button
              id={`${id}-hide-failed`}
              type="button"
              className="text-[11px] text-zinc-400 hover:text-zinc-200"
              onClick={() => setHideFailed((prev) => !prev)}
            >
              {hideFailed ? "Show failed" : "Hide failed"}
            </button>
          ) : null}
        </div>
        {effectiveCoupons.length === 0 ? (
          <p id={`${id}-coupons-empty`} className="text-sm text-zinc-500">
            {busy ? "Searching for codes…" : `No codes found for ${search?.store ?? "this store"}.`}
          </p>
        ) : (
          <ul id={`${id}-coupon-list`} className="flex flex-col gap-1">
            {visibleCoupons.map((coupon, index) => {
              const status = couponStatus(coupon);
              const badge = originBadge(coupon.origin);
              const active = running && progress?.code.toLowerCase() === coupon.code.toLowerCase();
              return (
                <li
                  id={`${id}-coupon-${index}`}
                  key={coupon.code}
                  className={cn("rounded-md bg-zinc-900 px-2 py-1.5", active && "ring-1 ring-sky-500", coupon.failed && !active && "opacity-60")}
                >
                  <div id={`${id}-coupon-row-${index}`} className="flex items-center gap-2">
                    <div id={`${id}-coupon-text-${index}`} className="min-w-0 flex-1">
                      <p id={`${id}-coupon-head-${index}`} className="flex min-w-0 flex-wrap items-center gap-1.5">
                        <span id={`${id}-coupon-code-${index}`} className="truncate font-mono text-sm text-zinc-100">
                          {coupon.code}
                        </span>
                        {coupon.discount ? (
                          <span id={`${id}-coupon-discount-${index}`} className="shrink-0 rounded bg-sky-950 px-1 text-[11px] text-sky-300">
                            {coupon.discount}
                          </span>
                        ) : null}
                        {badge ? (
                          <span id={`${id}-coupon-origin-${index}`} className={cn("shrink-0 rounded px-1 text-[11px]", badge.className)}>
                            {badge.label}
                          </span>
                        ) : null}
                        {coupon.saving ? (
                          <span id={`${id}-coupon-saving-${index}`} className="shrink-0 rounded bg-emerald-950 px-1 text-[11px] text-emerald-300">
                            saves {formatPrice(coupon.saving, coupon.currency)}
                          </span>
                        ) : null}
                        {status ? (
                          <span
                            id={`${id}-coupon-status-${index}`}
                            className={cn(
                              "shrink-0 text-[11px]",
                              status === "worked" && "text-emerald-400",
                              status === "accepted" && "text-teal-300",
                              status === "failed" && "text-red-400",
                              status === "tried" && "text-zinc-500",
                            )}
                          >
                            {status === "accepted" ? "accepted · check perks" : status}
                          </span>
                        ) : null}
                        {coupon.sources > 1 ? (
                          <span id={`${id}-coupon-sites-${index}`} className="shrink-0 text-[11px] text-zinc-500">
                            {coupon.sources} sites
                          </span>
                        ) : null}
                      </p>
                      {coupon.description ? (
                        <p id={`${id}-coupon-description-${index}`} className="line-clamp-2 text-xs text-zinc-300" title={coupon.description}>
                          {coupon.description}
                        </p>
                      ) : null}
                      {coupon.source ? (
                        <button
                          id={`${id}-coupon-source-${index}`}
                          type="button"
                          className="block max-w-full truncate text-left text-xs text-zinc-500 hover:text-sky-300"
                          title={coupon.source}
                          onClick={() => void createTab(coupon.source)}
                        >
                          {[coupon.expiry, hostOf(coupon.source)].filter(Boolean).join(" · ")}
                        </button>
                      ) : null}
                    </div>
                    <button
                      id={`${id}-coupon-copy-${index}`}
                      type="button"
                      className="rounded p-1 text-zinc-400 hover:bg-zinc-800 hover:text-zinc-100"
                      aria-label={`Copy ${coupon.code}`}
                      onClick={() => void navigator.clipboard.writeText(coupon.code).then(() => setCopied(coupon.code))}
                    >
                      {copied === coupon.code ? (
                        <Check id={`${id}-coupon-copied-${index}`} className="size-3.5" />
                      ) : (
                        <Copy id={`${id}-coupon-copy-icon-${index}`} className="size-3.5" />
                      )}
                    </button>
                    {onSave ? (
                      saved.has(coupon.code.toLowerCase()) ? (
                        <span id={`${id}-coupon-saved-${index}`} className="rounded p-1 text-emerald-400" title="Saved for this site" aria-label="Saved for this site">
                          <BookmarkCheck id={`${id}-coupon-saved-icon-${index}`} className="size-3.5" aria-hidden />
                        </span>
                      ) : (
                        <button
                          id={`${id}-coupon-save-${index}`}
                          type="button"
                          className="rounded p-1 text-zinc-400 hover:bg-zinc-800 hover:text-zinc-100"
                          aria-label={`Save ${coupon.code} for this site`}
                          title="Save for this site"
                          onClick={() => onSave(coupon.code)}
                        >
                          <Bookmark id={`${id}-coupon-save-icon-${index}`} className="size-3.5" aria-hidden />
                        </button>
                      )
                    ) : null}
                  </div>
                  <div id={`${id}-coupon-feedback-${index}`} className="mt-1 flex gap-1">
                    {(["tried", "worked", "failed"] as const).map((action) => (
                      <button
                        id={`${id}-coupon-${action}-${index}`}
                        key={action}
                        type="button"
                        disabled={running || busy || liveCoupons.length > 0}
                        className="rounded px-1.5 py-0.5 text-[11px] text-zinc-400 hover:bg-zinc-800 hover:text-zinc-100 disabled:opacity-40"
                        onClick={() => onMark(coupon.code, action)}
                      >
                        {action}
                      </button>
                    ))}
                  </div>
                </li>
              );
            })}
          </ul>
        )}
      </section>
      <p id={`${id}-note`} className="text-[11px] text-zinc-500">
        {search?.searchNote ? `${search.searchNote} ` : ""}Codes come from the web and may have expired.
      </p>
    </div>
  );
}
