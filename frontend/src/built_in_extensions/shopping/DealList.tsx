import { useEffect, useState } from "react";
import { Crosshair, ExternalLink } from "lucide-react";
import { Button } from "@/components/Button";
import { IconButton } from "@/components/IconButton";
import { createTab, setCouponFeedback } from "@/lib/browser-client";
import type { CouponSearch, ShoppingDeals } from "@type/browser";
import { CouponList } from "./CouponList";
import { CouponSearchStatus } from "./CouponSearchStatus";
import { DealSearchStatus } from "./DealSearchStatus";
import { DupeList } from "./DupeList";
import { absoluteImage, formatPrice, hostOf } from "./format";
import type { CouponsState } from "./use-coupons";
import { useDealProgress } from "./use-deal-progress";
import type { DupesState } from "./use-dupes";

type Focus = "coupons" | "prices" | "dupes";

/** The cheapest confirmed offer under this page's price, and how much it saves. */
function bestDeal(deals: ShoppingDeals) {
  const current = deals.product?.price;
  const best = deals.offers.find((offer) => offer.lower && offer.price !== null);
  if (!best || best.price === null || !current) {
    return null;
  }
  const saving = current - best.price;
  return { offer: best, saving, percent: Math.round((saving / current) * 100) };
}

/** Coupons from a product deal search, shown in the same list as a store-wide search. */
function dealCoupons(deals: ShoppingDeals | null): CouponSearch | null {
  if (!deals) {
    return null;
  }
  return {
    store: deals.store,
    coupons: deals.coupons,
    sources: deals.sources,
    summary: deals.summary,
    aiAvailable: deals.aiAvailable,
    checkedAt: deals.checkedAt,
    cached: deals.cached,
    searchNote: "",
    pagesRead: 0,
  };
}

function BestDeal({ id, deals }: { id: string; deals: ShoppingDeals }) {
  const best = bestDeal(deals);
  if (!best) {
    return null;
  }
  const currency = best.offer.currency || deals.product?.currency || "";
  return (
    <button
      id={id}
      type="button"
      className="flex items-center gap-2 rounded-md border border-emerald-800 bg-emerald-950/40 px-2 py-1.5 text-left hover:border-emerald-600"
      onClick={() => void createTab(best.offer.url)}
    >
      <span id={`${id}-text`} className="min-w-0 flex-1">
        <span id={`${id}-title`} className="block text-xs font-semibold text-emerald-300">
          Save {formatPrice(best.saving, currency)} ({best.percent}%)
        </span>
        <span id={`${id}-store`} className="block truncate text-xs text-zinc-300">
          {formatPrice(best.offer.price, currency)} at {best.offer.store || hostOf(best.offer.url)}
          {best.offer.variantMismatch ? " · check the variant" : ""}
        </span>
      </span>
      <ExternalLink id={`${id}-icon`} aria-hidden className="size-3.5 shrink-0 text-emerald-400" />
    </button>
  );
}

export function DealList({
  id,
  deals,
  busy,
  onSearch,
  onTrack,
  onFeedback,
  coupons,
  pricesOnly = false,
  savedCodes,
  onSaveCode,
  progressUrl = "",
  dupes,
}: {
  id: string;
  deals: ShoppingDeals | null;
  busy: boolean;
  onSearch: (force: boolean) => void;
  onTrack?: (url: string) => void;
  /** Receives deals after a code is marked, when coupons come from `deals`. */
  onFeedback?: (deals: ShoppingDeals) => void;
  /** Store-wide coupon search and Try all codes for an open tab. Without it, coupons come from `deals`. */
  coupons?: CouponsState;
  /** Skips coupons and opens on lower prices at other stores. */
  pricesOnly?: boolean;
  /** Codes already saved for this site. */
  savedCodes?: string[];
  /** Saves a found code for this site. Without it, codes have no Save button. */
  onSaveCode?: (code: string) => void;
  /** Page whose Compare Prices and Find Dupes steps are shown while searching. */
  progressUrl?: string;
  /** Find Dupes for an open tab. Without it, there is no Find Dupes button. */
  dupes?: DupesState;
}) {
  const dealProgress = useDealProgress(progressUrl);
  const dupeProgress = useDealProgress(progressUrl, "dupes");
  const [focus, setFocus] = useState<Focus | null>(() => {
    if (pricesOnly) {
      return "prices";
    }
    if (coupons?.search || coupons?.busy) {
      return "coupons";
    }
    if (dupes?.busy || (dupes?.dupes && !deals)) {
      return "dupes";
    }
    if (deals) {
      return "prices";
    }
    return null;
  });
  const [hidden, setHidden] = useState(false);

  // Coming back to a page that still has results (or a search in flight) reopens them.
  useEffect(() => {
    if (pricesOnly) {
      if (deals) {
        setFocus("prices");
        setHidden(false);
      }
      return;
    }
    if (coupons?.search || coupons?.busy) {
      setFocus("coupons");
      setHidden(false);
      return;
    }
    if (dupes?.busy || (dupes?.dupes && !deals)) {
      setFocus("dupes");
      setHidden(false);
      return;
    }
    if (deals) {
      setFocus("prices");
      setHidden(false);
    }
  }, [coupons?.busy, coupons?.search, coupons?.store, deals, dupes?.busy, dupes?.dupes, pricesOnly]);

  const couponSearch = coupons ? coupons.search : dealCoupons(deals);
  const couponBusy = coupons ? coupons.busy : busy;
  const dupeResult = dupes?.dupes ?? null;
  const dupesBusy = Boolean(dupes?.busy);
  const checkedAt = focus === "coupons" ? couponSearch?.checkedAt : focus === "dupes" ? dupeResult?.checkedAt : deals?.checkedAt;
  const minutes = checkedAt ? Math.max(0, Math.round((Date.now() - checkedAt) / 60000)) : null;
  const showingCoupons = Boolean(focus === "coupons" && couponSearch && !hidden);
  const showingPrices = Boolean(focus === "prices" && deals && !hidden);
  const showingDupes = Boolean(focus === "dupes" && dupeResult && !hidden);
  const showing = showingCoupons || showingPrices || showingDupes;
  const searching = (focus === "coupons" && couponBusy) || (focus === "prices" && busy) || (focus === "dupes" && dupesBusy);

  const choose = (next: Focus) => {
    const current = next === "coupons" ? couponSearch : next === "dupes" ? dupeResult : deals;
    const refresh = focus === next && Boolean(current) && !hidden;
    setFocus(next);
    setHidden(false);
    if (current && !refresh) {
      return;
    }
    if (next === "coupons" && coupons) {
      coupons.find(Boolean(current));
    } else if (next === "dupes" && dupes) {
      dupes.find(Boolean(current));
    } else {
      onSearch(Boolean(current));
    }
  };

  const markDealCoupon = (code: string, action: "tried" | "worked" | "failed") => {
    if (!deals?.key) {
      return;
    }
    void setCouponFeedback(deals.key, code, action).then((next) => onFeedback?.(next));
  };

  return (
    <div id={id} className="flex flex-col gap-3">
      <div id={`${id}-actions`} className="flex flex-col gap-2">
        <div id={`${id}-action-buttons`} className="flex w-full gap-2">
          {pricesOnly ? null : (
            <Button
              id={`${id}-coupons-find`}
              className="flex-1"
              variant={focus === "coupons" ? "primary" : "secondary"}
              disabled={couponBusy || Boolean(coupons?.trying)}
              onClick={() => choose("coupons")}
            >
              {couponBusy && focus === "coupons" ? "Searching…" : showingCoupons ? "Search again" : "Find Coupons"}
            </Button>
          )}
          <Button id={`${id}-prices-find`} className="flex-1" variant={focus === "prices" ? "primary" : "secondary"} disabled={busy} onClick={() => choose("prices")}>
            {busy && focus === "prices" ? "Searching…" : pricesOnly && deals ? "Search again" : "Compare Prices"}
          </Button>
          {dupes && !pricesOnly ? (
            <Button
              id={`${id}-dupes-find`}
              className="flex-1"
              variant={focus === "dupes" ? "primary" : "secondary"}
              disabled={dupesBusy}
              onClick={() => choose("dupes")}
            >
              {dupesBusy && focus === "dupes" ? "Searching…" : showingDupes ? "Search again" : "Find Dupes"}
            </Button>
          ) : null}
        </div>
        {showing || minutes !== null ? (
          <div id={`${id}-action-meta`} className="flex items-center justify-between gap-2">
            {showing ? (
              <Button id={`${id}-clear`} variant="ghost" disabled={Boolean(searching) || Boolean(coupons?.trying)} onClick={() => setHidden(true)}>
                Clear results
              </Button>
            ) : (
              <span id={`${id}-clear-spacer`} />
            )}
            {minutes !== null ? (
              <p id={`${id}-checked`} className="text-xs text-zinc-500">
                {minutes < 1 ? "Checked just now" : `Checked ${minutes}m ago`}
              </p>
            ) : null}
          </div>
        ) : null}
      </div>
      {focus === "coupons" && coupons && (coupons.busy || !hidden) ? (
        <CouponSearchStatus id={`${id}-coupon-search`} live={coupons.busy} progress={coupons.searchProgress} log={coupons.searchLog} />
      ) : null}
      {focus === "prices" && progressUrl && (busy || !hidden) ? (
        <DealSearchStatus id={`${id}-price-search`} live={busy} progress={dealProgress.progress} log={dealProgress.log} />
      ) : null}
      {focus === "dupes" && progressUrl && (dupesBusy || !hidden) ? (
        <DealSearchStatus id={`${id}-dupe-search`} live={dupesBusy} progress={dupeProgress.progress} log={dupeProgress.log} />
      ) : null}
      {showingDupes && dupeResult ? <DupeList id={`${id}-dupes`} result={dupeResult} onTrack={onTrack} /> : null}
      {showingCoupons && couponSearch ? (
        coupons ? (
          <CouponList
            id={`${id}-coupon-results`}
            search={couponSearch}
            progress={coupons.progress}
            trying={coupons.trying}
            fieldFound={Boolean(coupons.field?.found)}
            onTryAll={coupons.tryAll}
            onCancel={coupons.cancel}
            onMark={coupons.mark}
            savedCodes={savedCodes}
            onSave={onSaveCode}
          />
        ) : (
          <CouponList
            id={`${id}-coupon-results`}
            search={couponSearch}
            progress={null}
            trying={false}
            fieldFound={false}
            canTry={false}
            onTryAll={() => undefined}
            onCancel={() => undefined}
            onMark={markDealCoupon}
            savedCodes={savedCodes}
            onSave={onSaveCode}
          />
        )
      ) : null}
      {showingPrices && deals && !deals.aiAvailable ? (
        <p id={`${id}-ai-hint`} className="text-xs text-zinc-500">
          Add an AI provider in Settings for summaries.
        </p>
      ) : null}
      {showingPrices && deals?.summary ? (
        <p id={`${id}-summary`} className="whitespace-pre-wrap text-sm text-zinc-200">
          {deals.summary}
        </p>
      ) : null}
      {showingPrices && deals ? <BestDeal id={`${id}-best`} deals={deals} /> : null}
      {showingPrices && deals ? (
        <>
          <section id={`${id}-offers`} className="flex flex-col gap-1">
            <h3 id={`${id}-offers-title`} className="text-xs font-semibold uppercase tracking-wide text-zinc-500">
              {deals.offers.some((offer) => offer.verified) ? "Verified prices" : "Unverified prices"}
            </h3>
            {deals.searchNote ? (
              <p id={`${id}-search-note`} className="text-xs text-zinc-500">
                {deals.searchNote}
              </p>
            ) : null}
            {deals.offers.length > 0 && deals.product?.price && !deals.offers.some((offer) => offer.lower) ? (
              <p id={`${id}-offers-none-lower`} className="text-xs text-zinc-400">
                None of these are lower than {formatPrice(deals.product.price, deals.product.currency)} here.
              </p>
            ) : null}
            {deals.offers.length === 0 ? (
              <p id={`${id}-offers-empty`} className="text-sm text-zinc-500">
                {pricesOnly ? "No price could be confirmed." : "No lower price found."}
              </p>
            ) : (
              <ul id={`${id}-offer-list`} className="flex flex-col gap-1">
                {deals.offers.map((offer, index) => (
                  <li id={`${id}-offer-${index}`} key={offer.url} className="rounded-md bg-zinc-900 px-2 py-1.5">
                    <div id={`${id}-offer-row-${index}`} className="flex items-center gap-1">
                      {!offer.variantMismatch && offer.imageUrl ? (
                        <img
                          id={`${id}-offer-image-${index}`}
                          src={absoluteImage(offer.imageUrl, offer.url)}
                          alt=""
                          className="size-12 shrink-0 rounded bg-zinc-800 object-contain"
                        />
                      ) : null}
                      <button
                        id={`${id}-offer-open-${index}`}
                        type="button"
                        className="flex min-w-0 flex-1 items-center gap-2 text-left hover:text-sky-300"
                        onClick={() => void createTab(offer.url)}
                      >
                        <span id={`${id}-offer-text-${index}`} className="min-w-0 flex-1">
                          <span id={`${id}-offer-store-${index}`} className="block truncate text-sm">
                            {offer.store || hostOf(offer.url)}
                            {offer.verified ? "" : " · unverified"}
                            {offer.lower ? " · lower" : ""}
                            {offer.variantMismatch ? " · may be a different variant" : ""}
                          </span>
                          {offer.note || offer.shipping ? (
                            <span id={`${id}-offer-note-${index}`} className="block truncate text-xs text-zinc-400">
                              {[offer.note, offer.shipping].filter(Boolean).join(" · ")}
                            </span>
                          ) : null}
                        </span>
                        <span id={`${id}-offer-price-${index}`} className={offer.lower ? "shrink-0 text-sm font-medium text-emerald-300" : "shrink-0 text-sm font-medium"}>
                          {formatPrice(offer.price, offer.currency || deals.product?.currency || "")}
                        </span>
                      </button>
                      <button
                        id={`${id}-offer-link-${index}`}
                        type="button"
                        className="inline-flex size-6 shrink-0 items-center justify-center rounded text-zinc-500 hover:bg-zinc-800 hover:text-zinc-100"
                        aria-label="Open offer"
                        title="Open offer"
                        onClick={() => void createTab(offer.url)}
                      >
                        <ExternalLink id={`${id}-offer-icon-${index}`} aria-hidden className="size-3.5" />
                      </button>
                      {onTrack ? (
                        <IconButton id={`${id}-offer-track-${index}`} label="Track" className="size-6 text-zinc-500" onClick={() => onTrack(offer.url)}>
                          <Crosshair id={`${id}-offer-track-icon-${index}`} aria-hidden />
                        </IconButton>
                      ) : null}
                    </div>
                  </li>
                ))}
              </ul>
            )}
          </section>
          <p id={`${id}-prices-note`} className="text-[11px] text-zinc-500">
            Prices come from web search results and may have expired.
          </p>
        </>
      ) : null}
    </div>
  );
}
