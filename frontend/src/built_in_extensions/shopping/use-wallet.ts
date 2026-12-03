import { useCallback, useEffect, useMemo, useState } from "react";
import {
  deleteWalletItem,
  listWallet,
  onWalletChanged,
  saveWalletCoupon,
  saveWalletGiftCard,
  setWalletDomainMuted,
} from "@/lib/browser-client";
import type { Wallet, WalletCouponInput, WalletGiftCardInput } from "@type/browser";
import { errorText } from "../use-page-tool";

const EMPTY_WALLET: Wallet = { coupons: [], giftCards: [], mutedDomains: [] };

/** `host` is the saved site or one of its subdomains. Matches the rule in `wallet.rs`. */
export function walletMatches(saved: string, host: string) {
  return Boolean(saved) && Boolean(host) && (host === saved || host.endsWith(`.${saved}`));
}

/** Saved items and mutes that apply to the page host `host`. */
export function walletForHost(wallet: Wallet, host: string): Wallet {
  if (!host) {
    return EMPTY_WALLET;
  }
  return {
    coupons: wallet.coupons.filter((coupon) => walletMatches(coupon.domain, host)),
    giftCards: wallet.giftCards.filter((card) => walletMatches(card.domain, host)),
    mutedDomains: wallet.mutedDomains.filter((domain) => walletMatches(domain, host)),
  };
}

/** The broadest saved site covering `host`, which is the one a mute applies to. */
export function walletDomain(wallet: Wallet, host: string) {
  const domains = [...wallet.coupons.map((coupon) => coupon.domain), ...wallet.giftCards.map((card) => card.domain)].filter((domain) =>
    walletMatches(domain, host),
  );
  return domains.reduce((best, domain) => (!best || domain.length < best.length ? domain : best), "");
}

/** Every saved coupon and gift card, narrowed to the page host `host`, with edits that keep it current. */
export function useWallet(host: string) {
  const [wallet, setWallet] = useState<Wallet>(EMPTY_WALLET);
  const [error, setError] = useState("");

  useEffect(() => {
    let live = true;
    void listWallet()
      .then((next) => live && setWallet(next))
      .catch((reason: unknown) => live && setError(errorText(reason)));
    const listen = onWalletChanged((next) => {
      setWallet(next);
      setError("");
    });
    return () => {
      live = false;
      void listen.then((unlisten) => unlisten());
    };
  }, []);

  const site = useMemo(() => walletForHost(wallet, host), [wallet, host]);
  const muted = site.mutedDomains.length > 0;

  const apply = useCallback((task: Promise<Wallet>) => {
    return task.then((next) => {
      setWallet(next);
      setError("");
      return next;
    });
  }, []);

  /** Rejects with the reason, so a form can show it beside its fields. */
  const saveCoupon = useCallback((input: WalletCouponInput) => apply(saveWalletCoupon(input)), [apply]);
  const saveGiftCard = useCallback((input: WalletGiftCardInput) => apply(saveWalletGiftCard(input)), [apply]);

  const remove = useCallback(
    (id: string) => {
      void apply(deleteWalletItem(id)).catch((reason: unknown) => setError(errorText(reason)));
    },
    [apply],
  );

  const setMuted = useCallback(
    (next: boolean) => {
      const domain = walletDomain(wallet, host) || host;
      if (!domain) {
        return;
      }
      void apply(setWalletDomainMuted(domain, next)).catch((reason: unknown) => setError(errorText(reason)));
    },
    [apply, host, wallet],
  );

  return {
    wallet,
    coupons: site.coupons,
    giftCards: site.giftCards,
    muted,
    error,
    saveCoupon,
    saveGiftCard,
    remove,
    setMuted,
  };
}

export type WalletState = ReturnType<typeof useWallet>;
