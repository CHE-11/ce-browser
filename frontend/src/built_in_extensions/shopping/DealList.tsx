import { useEffect, useState } from "react";
import { Crosshair, ExternalLink, Square } from "lucide-react";
import { Button } from "@/components/Button";
import { IconButton } from "@/components/IconButton";
import { cn } from "@/lib/cn";
import { cancelShoppingSearch, createTab, setCouponFeedback } from "@/lib/browser-client";
import type { CouponSearch, Offer, ShoppingDeals, Wallet } from "@type/browser";
import { CouponList } from "./CouponList";
import { CouponSearchStatus } from "./CouponSearchStatus";
import { DealSearchStatus } from "./DealSearchStatus";
import { DupeList } from "./DupeList";
import { absoluteImage, formatPrice, hostOf } from "./format";
import type { CouponsState } from "./use-coupons";
import { useDealProgress } from "./use-deal-progress";
import type { DupesState } from "./use-dupes";
import { walletForHost } from "./use-wallet";
import { giftCardTotal } from "./wallet-format";

type Focus = "coupons" | "prices" | "dupes";

function conditionLabel(condition?: string) {
  if (condition === "refurbished") {
    return "Refurbished";
  }
  if (condition === "open_box") {
    return "Open Box";
  }
  if (condition === "used") {
    return "Used";
  }
  return "";
}

/** The cheapest verified in-stock confirmed offer under this page's price, and how much it saves. */
function bestDeal(deals: ShoppingDeals) {
  const current = deals.product?.price;
  const best = deals.offers.find((offer) => offer.verified && !offer.outOfStock && offer.lower && offer.price !== null);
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

function OfferRow({
  id,
  offer,
  fallbackCurrency,
  wallet,
  onTrack,
}: {
  id: string;
  offer: Offer;
  fallbackCurrency: string;
  wallet?: Wallet;
  onTrack?: (url: string) => void;
}) {
  const storeHost = offer.store || hostOf(offer.url);
  const siteWallet = wallet && storeHost ? walletForHost(wallet, storeHost) : null;
  const cardBadge = siteWallet && siteWallet.giftCards.length > 0 ? `${giftCardTotal(siteWallet.giftCards)} gift card` : "";
  const couponBadge =
    siteWallet && siteWallet.coupons.length > 0
      ? `${siteWallet.coupons.length} ${siteWallet.coupons.length === 1 ? "coupon" : "coupons"} saved`
      : "";
  const condition = conditionLabel(offer.condition);

  return (
    <li id={id} className={cn("rounded-md bg-zinc-900 px-2 py-1.5", offer.outOfStock && "opacity-60")}>
      <div id={`${id}-row`} className="flex items-center gap-1">
        {!offer.variantMismatch && offer.imageUrl ? (
          <img
            id={`${id}-image`}
            src={absoluteImage(offer.imageUrl, offer.url)}
            alt=""
            className="size-12 shrink-0 rounded bg-zinc-800 object-contain"
          />
        ) : null}
        <button
          id={`${id}-open`}
          type="button"
          className="flex min-w-0 flex-1 items-center gap-2 text-left hover:text-sky-300"
          onClick={() => void createTab(offer.url)}
        >
          <span id={`${id}-text`} className="min-w-0 flex-1">
            <span id={`${id}-store`} className="flex flex-wrap items-center gap-1 text-sm">
              <span id={`${id}-store-name`} className="truncate">
                {storeHost}
              </span>
              {!offer.verified ? (
                <span id={`${id}-unverified`} className="text-xs text-zinc-500">
                  · unverified
                </span>
              ) : null}
              {offer.lower && !offer.outOfStock ? (
                <span id={`${id}-lower`} className="text-xs text-emerald-400">
                  · lower
                </span>
              ) : null}
              {offer.outOfStock ? (
                <span id={`${id}-oos`} className="rounded bg-zinc-800 px-1 text-[10px] text-amber-300">
                  Out of stock
                </span>
              ) : null}
              {condition ? (
                <span id={`${id}-condition`} className="rounded bg-sky-950 px-1 text-[10px] text-sky-300">
                  {condition}
                </span>
              ) : null}
              {offer.variantMismatch ? (
                <span id={`${id}-variant`} className="text-xs text-zinc-400">
                  · check variant
                </span>
              ) : null}
            </span>
            {offer.note || offer.shipping ? (
              <span id={`${id}-note`} className="block truncate text-xs text-zinc-400">
                {[offer.note, offer.shipping].filter(Boolean).join(" · ")}
              </span>
            ) : null}
            {cardBadge || couponBadge ? (
              <span id={`${id}-wallet`} className="mt-0.5 flex flex-wrap gap-1">
                {cardBadge ? (
                  <span id={`${id}-wallet-card`} className="rounded bg-emerald-950 px-1 text-[10px] text-emerald-300">
                    {cardBadge}
                  </span>
                ) : null}
                {couponBadge ? (
                  <span id={`${id}-wallet-coupons`} className="rounded bg-sky-950 px-1 text-[10px] text-sky-300">
                    {couponBadge}
                  </span>
                ) : null}
              </span>
            ) : null}
          </span>
          <span
            id={`${id}-price`}
            className={offer.lower && !offer.outOfStock ? "shrink-0 text-sm font-medium text-emerald-300" : "shrink-0 text-sm font-medium"}
          >
            {formatPrice(offer.price, offer.currency || fallbackCurrency)}
          </span>
        </button>
        <button
          id={`${id}-link`}
          type="button"
          className="inline-flex size-6 shrink-0 items-center justify-center rounded text-zinc-500 hover:bg-zinc-800 hover:text-zinc-100"
          aria-label="Open offer"
          title="Open offer"
          onClick={() => void createTab(offer.url)}
        >
          <ExternalLink id={`${id}-icon`} aria-hidden className="size-3.5" />
        </button>
        {onTrack ? (
          <IconButton id={`${id}-track`} label="Track" className="size-6 text-zinc-500" onClick={() => onTrack(offer.url)}>
            <Crosshair id={`${id}-track-icon`} aria-hidden />
          </IconButton>
        ) : null}
      </div>
    </li>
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
  wallet,
  onTryCode,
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
  /** Full saved wallet across stores, used to highlight offers with saved gift cards or coupons. */
  wallet?: Wallet;
  /** Tests a custom code directly from the coupon list. */
  onTryCode?: (code: string) => void;
}) {
  const dealProgress = useDealProgress(progressUrl);
  const dupeProgress = useDealProgress(progressUrl, "dupes");
  const [inStockOnly, setInStockOnly] = useState(false);
  const [newOnly, setNewOnly] = useState(false);
  const [hideVariants, setHideVariants] = useState(false);
  const hasCouponResults = Boolean(coupons?.search || coupons?.liveCoupons.length);
  const [focus, setFocus] = useState<Focus | null>(() => {
    if (pricesOnly) {
      return "prices";
    }
    if (hasCouponResults || coupons?.busy || coupons?.trying) {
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
    if (hasCouponResults || coupons?.busy || coupons?.trying) {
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
  }, [coupons?.busy, coupons?.trying, hasCouponResults, coupons?.store, deals, dupes?.busy, dupes?.dupes, pricesOnly]);

  const couponSearch = coupons ? coupons.search : dealCoupons(deals);
  const couponBusy = coupons ? coupons.busy : busy;
  const liveCoupons = coupons?.liveCoupons ?? [];
  const dupeResult = dupes?.dupes ?? null;
  const dupesBusy = Boolean(dupes?.busy);
  const checkedAt = focus === "coupons" ? couponSearch?.checkedAt : focus === "dupes" ? dupeResult?.checkedAt : deals?.checkedAt;
  const minutes = checkedAt ? Math.max(0, Math.round((Date.now() - checkedAt) / 60000)) : null;
  const showingCoupons = Boolean(
    focus === "coupons" && !hidden && (couponSearch || couponBusy || coupons?.trying || liveCoupons.length > 0),
  );
  const showingPrices = Boolean(focus === "prices" && deals && !hidden);
  const showingDupes = Boolean(focus === "dupes" && dupeResult && !hidden);
  const showing = showingCoupons || showingPrices || showingDupes;
  const searching = (focus === "coupons" && couponBusy) || (focus === "prices" && busy) || (focus === "dupes" && dupesBusy);
  const couponSearching = coupons ? coupons.busy || coupons.trying : busy && focus === "coupons";
  const priceSearching = busy && (Boolean(coupons) || pricesOnly || focus === "prices");
  const dupeSearching = dupesBusy;
  const couponBadgeCount = liveCoupons.length || (couponSearch?.coupons.length ?? 0);
  const lowerOffersCount = deals ? deals.offers.filter((offer) => offer.lower && !offer.outOfStock).length : 0;
  const verifiedOffers = deals ? deals.offers.filter((offer) => offer.verified) : [];
  const unverifiedOffers = deals ? deals.offers.filter((offer) => !offer.verified) : [];
  const liveOffers = dealProgress.progress?.offers ?? [];
  const filteredVerified = verifiedOffers.filter((offer) => {
    if (inStockOnly && offer.outOfStock) {
      return false;
    }
    if (newOnly && offer.condition && offer.condition !== "new") {
      return false;
    }
    if (hideVariants && offer.variantMismatch) {
      return false;
    }
    return true;
  });
  const showOfferFilters =
    verifiedOffers.some((offer) => offer.outOfStock || (offer.condition && offer.condition !== "new") || offer.variantMismatch);

  const stopSearch = (next: Focus) => {
    if (next === "coupons" && coupons) {
      coupons.stop();
      return;
    }
    if (next === "dupes" && dupes) {
      dupes.stop();
      return;
    }
    if (progressUrl) {
      void cancelShoppingSearch("prices", progressUrl);
    }
  };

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
              disabled={Boolean(coupons?.stopping) || (!couponSearching && couponBusy)}
              onClick={() => (couponSearching ? stopSearch("coupons") : choose("coupons"))}
            >
              {couponSearching ? (
                <>
                  <Square id={`${id}-coupons-stop`} aria-hidden className="size-3 fill-current" />
                  {coupons?.stopping ? "Stopping…" : "Stop"}
                </>
              ) : showingCoupons ? (
                "Search again"
              ) : couponBadgeCount > 0 ? (
                `Find Coupons (${couponBadgeCount})`
              ) : (
                "Find Coupons"
              )}
            </Button>
          )}
          <Button
            id={`${id}-prices-find`}
            className="flex-1"
            variant={focus === "prices" ? "primary" : "secondary"}
            disabled={busy && !priceSearching}
            onClick={() => (priceSearching ? stopSearch("prices") : choose("prices"))}
          >
            {priceSearching ? (
              <>
                <Square id={`${id}-prices-stop`} aria-hidden className="size-3 fill-current" />
                Stop
              </>
            ) : pricesOnly && deals ? (
              "Search again"
            ) : lowerOffersCount > 0 ? (
              `Compare Prices (${lowerOffersCount} lower)`
            ) : deals && deals.offers.length > 0 ? (
              `Compare Prices (${deals.offers.length})`
            ) : (
              "Compare Prices"
            )}
          </Button>
          {dupes && !pricesOnly ? (
            <Button
              id={`${id}-dupes-find`}
              className="flex-1"
              variant={focus === "dupes" ? "primary" : "secondary"}
              onClick={() => (dupeSearching ? stopSearch("dupes") : choose("dupes"))}
            >
              {dupeSearching ? (
                <>
                  <Square id={`${id}-dupes-stop`} aria-hidden className="size-3 fill-current" />
                  Stop
                </>
              ) : showingDupes ? (
                "Search again"
              ) : dupeResult && dupeResult.dupes.length > 0 ? (
                `Find Dupes (${dupeResult.dupes.length})`
              ) : (
                "Find Dupes"
              )}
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
      {focus === "prices" && busy && !hidden && liveOffers.length > 0 ? (
        <section id={`${id}-live-offers`} className="flex flex-col gap-1">
          <h3 id={`${id}-live-offers-title`} className="text-xs font-semibold uppercase tracking-wide text-zinc-500">
            Confirmed so far
          </h3>
          <ul id={`${id}-live-offer-list`} className="flex flex-col gap-1">
            {liveOffers.map((offer, index) => (
              <OfferRow
                id={`${id}-live-offer-${index}`}
                key={`live-${offer.url}`}
                offer={offer}
                fallbackCurrency={dealProgress.progress?.currency || ""}
                wallet={wallet}
                onTrack={onTrack}
              />
            ))}
          </ul>
        </section>
      ) : null}
      {focus === "dupes" && progressUrl && (dupesBusy || !hidden) ? (
        <DealSearchStatus id={`${id}-dupe-search`} live={dupesBusy} progress={dupeProgress.progress} log={dupeProgress.log} />
      ) : null}
      {showingDupes && dupeResult ? <DupeList id={`${id}-dupes`} result={dupeResult} onTrack={onTrack} /> : null}
      {showingCoupons ? (
        coupons ? (
          <CouponList
            id={`${id}-coupon-results`}
            search={couponSearch}
            progress={coupons.progress}
            trying={coupons.trying}
            fieldFound={Boolean(coupons.field?.found)}
            onTryAll={() => coupons.tryAll(savedCodes)}
            onCancel={coupons.cancel}
            onMark={coupons.mark}
            savedCodes={savedCodes}
            onSave={onSaveCode}
            liveCoupons={liveCoupons}
            busy={coupons.busy}
            onTryCode={onTryCode}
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
              {verifiedOffers.length > 0 ? "Verified prices" : "Offers"}
            </h3>
            {deals.searchNote ? (
              <p id={`${id}-search-note`} className="text-xs text-zinc-500">
                {deals.searchNote}
              </p>
            ) : null}
            {showOfferFilters ? (
              <div id={`${id}-offer-filters`} className="flex flex-wrap gap-1 py-0.5">
                {verifiedOffers.some((o) => o.outOfStock) ? (
                  <button
                    id={`${id}-filter-instock`}
                    type="button"
                    className={cn(
                      "rounded px-1.5 py-0.5 text-[11px]",
                      inStockOnly ? "bg-sky-900 text-sky-200" : "bg-zinc-900 text-zinc-400 hover:text-zinc-200",
                    )}
                    onClick={() => setInStockOnly((v) => !v)}
                  >
                    In stock
                  </button>
                ) : null}
                {verifiedOffers.some((o) => o.condition && o.condition !== "new") ? (
                  <button
                    id={`${id}-filter-new`}
                    type="button"
                    className={cn(
                      "rounded px-1.5 py-0.5 text-[11px]",
                      newOnly ? "bg-sky-900 text-sky-200" : "bg-zinc-900 text-zinc-400 hover:text-zinc-200",
                    )}
                    onClick={() => setNewOnly((v) => !v)}
                  >
                    New only
                  </button>
                ) : null}
                {verifiedOffers.some((o) => o.variantMismatch) ? (
                  <button
                    id={`${id}-filter-variants`}
                    type="button"
                    className={cn(
                      "rounded px-1.5 py-0.5 text-[11px]",
                      hideVariants ? "bg-sky-900 text-sky-200" : "bg-zinc-900 text-zinc-400 hover:text-zinc-200",
                    )}
                    onClick={() => setHideVariants((v) => !v)}
                  >
                    Hide variants
                  </button>
                ) : null}
              </div>
            ) : null}
            {deals.offers.length > 0 && deals.product?.price && !deals.offers.some((offer) => offer.lower && !offer.outOfStock) ? (
              <p id={`${id}-offers-none-lower`} className="text-xs text-zinc-400">
                None of these are lower than {formatPrice(deals.product.price, deals.product.currency)} here.
              </p>
            ) : null}
            {filteredVerified.length === 0 && unverifiedOffers.length === 0 ? (
              <p id={`${id}-offers-empty`} className="text-sm text-zinc-500">
                {pricesOnly ? "No price could be confirmed." : "No lower price found."}
              </p>
            ) : filteredVerified.length > 0 ? (
              <ul id={`${id}-offer-list`} className="flex flex-col gap-1">
                {filteredVerified.map((offer, index) => (
                  <OfferRow
                    id={`${id}-offer-${index}`}
                    key={offer.url}
                    offer={offer}
                    fallbackCurrency={deals.product?.currency || ""}
                    wallet={wallet}
                    onTrack={onTrack}
                  />
                ))}
              </ul>
            ) : null}
            {unverifiedOffers.length > 0 ? (
              <details id={`${id}-unverified-details`} className="mt-1 rounded-md border border-zinc-800 px-2 py-1" open={filteredVerified.length === 0}>
                <summary id={`${id}-unverified-summary`} className="cursor-pointer text-xs text-zinc-400 hover:text-zinc-200">
                  More offers (unverified · {unverifiedOffers.length})
                </summary>
                <ul id={`${id}-unverified-list`} className="mt-1.5 flex flex-col gap-1">
                  {unverifiedOffers.map((offer, index) => (
                    <OfferRow
                      id={`${id}-unverified-offer-${index}`}
                      key={`unverified-${offer.url}`}
                      offer={offer}
                      fallbackCurrency={deals.product?.currency || ""}
                      wallet={wallet}
                      onTrack={onTrack}
                    />
                  ))}
                </ul>
              </details>
            ) : null}
          </section>
          <p id={`${id}-prices-note`} className="text-[11px] text-zinc-500">
            Prices come from web search results and may have expired.
          </p>
        </>
      ) : null}
    </div>
  );
}
