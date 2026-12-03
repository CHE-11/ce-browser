import { useEffect, useRef, useState } from "react";
import { Gift, TicketPercent, X } from "lucide-react";
import { Button } from "@/components/Button";
import { IconButton } from "@/components/IconButton";
import { PopupFrame } from "@/components/PopupFrame";
import { closeThisPopup, listWallet, onWalletChanged, setWalletDomainMuted, toggleShoppingPanel } from "@/lib/browser-client";
import type { Wallet } from "@type/browser";
import { errorText } from "../use-page-tool";
import { formatPrice } from "./format";
import { CopyButton } from "./SavedRows";
import { walletForHost } from "./use-wallet";
import { addedLabel } from "./wallet-format";

const VISIBLE_MS = 15000;
const LIST_LIMIT = 3;

function promptTitle(coupons: number, giftCards: number) {
  if (coupons > 0 && giftCards > 0) {
    return "Saved coupons and gift cards";
  }
  if (giftCards > 0) {
    return giftCards === 1 ? "Saved gift card" : "Saved gift cards";
  }
  return coupons === 1 ? "Saved coupon" : "Saved coupons";
}

/** Reminds the user of coupons and gift cards saved for the site a tab just opened. It closes
 * itself after a while unless the pointer rests on it. */
export function SavedPrompt({ params }: { params: URLSearchParams }) {
  const host = params.get("host") ?? "";
  const domain = params.get("domain") || host;
  const [wallet, setWallet] = useState<Wallet | null>(null);
  const [hovered, setHovered] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const left = useRef(VISIBLE_MS);

  useEffect(() => {
    let live = true;
    void listWallet()
      .then((next) => live && setWallet(next))
      .catch(() => live && void closeThisPopup());
    const listen = onWalletChanged(setWallet);
    return () => {
      live = false;
      void listen.then((unlisten) => unlisten());
    };
  }, []);

  useEffect(() => {
    if (hovered || busy) {
      return;
    }
    const started = Date.now();
    const timer = window.setTimeout(() => void closeThisPopup(), left.current);
    return () => {
      window.clearTimeout(timer);
      left.current = Math.max(3000, left.current - (Date.now() - started));
    };
  }, [hovered, busy]);

  const site = wallet ? walletForHost(wallet, host) : null;
  const coupons = site?.coupons ?? [];
  const giftCards = site?.giftCards ?? [];
  const empty = site !== null && coupons.length === 0 && giftCards.length === 0;

  useEffect(() => {
    if (empty) {
      void closeThisPopup();
    }
  }, [empty]);

  const run = (task: () => Promise<unknown>) => {
    setBusy(true);
    setError("");
    task()
      .then(() => closeThisPopup())
      .catch((reason: unknown) => {
        setError(errorText(reason));
        setBusy(false);
      });
  };

  const moreCoupons = coupons.length - LIST_LIMIT;
  const moreCards = giftCards.length - LIST_LIMIT;

  return (
    <PopupFrame id="saved-prompt" width={340} role="dialog" labelledBy="saved-prompt-title" ready={site !== null && !empty}>
      <div id="saved-prompt-body" className="flex flex-col gap-3 p-4" onMouseEnter={() => setHovered(true)} onMouseLeave={() => setHovered(false)}>
        <div id="saved-prompt-header" className="flex items-start gap-2">
          <div id="saved-prompt-heading" className="min-w-0 flex-1">
            <h2 id="saved-prompt-title" className="truncate text-sm font-medium text-zinc-100">
              {promptTitle(coupons.length, giftCards.length)}
            </h2>
            <p id="saved-prompt-site" className="truncate text-xs text-zinc-400" title={host}>
              for {host}
            </p>
          </div>
          <IconButton id="saved-prompt-close" label="Close" className="size-7" disabled={busy} onClick={() => void closeThisPopup()}>
            <X id="saved-prompt-close-icon" aria-hidden />
          </IconButton>
        </div>

        {coupons.length > 0 ? (
          <ul id="saved-prompt-coupons" className="flex flex-col gap-1">
            {coupons.slice(0, LIST_LIMIT).map((coupon) => (
              <li id={`saved-prompt-coupon-${coupon.id}`} key={coupon.id} className="flex items-start gap-2 rounded-md bg-zinc-800/60 px-2 py-1.5">
                <TicketPercent id={`saved-prompt-coupon-icon-${coupon.id}`} className="mt-0.5 size-4 shrink-0 text-sky-300" aria-hidden />
                <div id={`saved-prompt-coupon-text-${coupon.id}`} className="min-w-0 flex-1">
                  <p id={`saved-prompt-coupon-code-${coupon.id}`} className="truncate font-mono text-sm text-zinc-100" title={coupon.code}>
                    {coupon.code}
                  </p>
                  {coupon.notes ? (
                    <p id={`saved-prompt-coupon-notes-${coupon.id}`} className="line-clamp-2 text-xs text-zinc-300" title={coupon.notes}>
                      {coupon.notes}
                    </p>
                  ) : null}
                  <p id={`saved-prompt-coupon-added-${coupon.id}`} className="text-[11px] text-zinc-500">
                    {addedLabel(coupon.addedAt)}
                  </p>
                </div>
                <CopyButton id={`saved-prompt-coupon-copy-${coupon.id}`} text={coupon.code} label={`Copy ${coupon.code}`} />
              </li>
            ))}
            {moreCoupons > 0 ? (
              <li id="saved-prompt-coupons-more" className="px-2 text-xs text-zinc-500">
                +{moreCoupons} more {moreCoupons === 1 ? "coupon" : "coupons"}
              </li>
            ) : null}
          </ul>
        ) : null}

        {giftCards.length > 0 ? (
          <ul id="saved-prompt-gift-cards" className="flex flex-col gap-1">
            {giftCards.slice(0, LIST_LIMIT).map((card) => (
              <li id={`saved-prompt-gift-card-${card.id}`} key={card.id} className="flex items-start gap-2 rounded-md bg-zinc-800/60 px-2 py-1.5">
                <Gift id={`saved-prompt-gift-card-icon-${card.id}`} className="mt-0.5 size-4 shrink-0 text-emerald-300" aria-hidden />
                <div id={`saved-prompt-gift-card-text-${card.id}`} className="min-w-0 flex-1">
                  <p id={`saved-prompt-gift-card-amount-${card.id}`} className="text-sm font-medium text-emerald-300">
                    {formatPrice(card.amount, card.currency)}
                  </p>
                  {card.notes ? (
                    <p id={`saved-prompt-gift-card-notes-${card.id}`} className="line-clamp-2 text-xs text-zinc-300" title={card.notes}>
                      {card.notes}
                    </p>
                  ) : null}
                  <p id={`saved-prompt-gift-card-added-${card.id}`} className="text-[11px] text-zinc-500">
                    {addedLabel(card.addedAt)}
                  </p>
                </div>
              </li>
            ))}
            {moreCards > 0 ? (
              <li id="saved-prompt-gift-cards-more" className="px-2 text-xs text-zinc-500">
                +{moreCards} more {moreCards === 1 ? "gift card" : "gift cards"}
              </li>
            ) : null}
          </ul>
        ) : null}

        {error ? (
          <p id="saved-prompt-error" className="text-xs text-amber-300">
            {error}
          </p>
        ) : null}

        <div id="saved-prompt-actions" className="flex items-center justify-between gap-2">
          <Button
            id="saved-prompt-mute"
            variant="ghost"
            size="sm"
            className="whitespace-nowrap"
            disabled={busy}
            title={`Stop reminding me on ${domain}`}
            onClick={() => run(() => setWalletDomainMuted(domain, true))}
          >
            Don't show again
          </Button>
          <Button id="saved-prompt-open" variant="primary" size="sm" className="whitespace-nowrap" disabled={busy} onClick={() => run(() => toggleShoppingPanel(true))}>
            Open in Shopping
          </Button>
        </div>
      </div>
    </PopupFrame>
  );
}
