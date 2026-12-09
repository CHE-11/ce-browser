import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { detectCouponField, setStoreCouponFeedback } from "@/lib/browser-client";
import type { Coupon, CouponField, CouponSearch, CouponTryProgress } from "@type/browser";
import { errorText } from "../use-page-tool";
import { siteDomain } from "./format";
import { readSession, searchCoupons, stopCoupons, subscribeCoupons, testCoupons, writeSession } from "./coupon-session";

const FIELD_RECHECK_MS = [1500, 4000];
const RECENT_FAIL_MS = 24 * 60 * 60 * 1000;

/** Codes worth trying: saved wallet codes first, then scraped codes (non-guess before guesses), skipping codes that failed in the last day unless all did. */
export function codesToTry(search: CouponSearch, savedCodes: string[] = []) {
  const now = Date.now();
  const fresh = search.coupons.filter((coupon) => !(coupon.failed && now - coupon.triedAt < RECENT_FAIL_MS));
  const pool = fresh.length > 0 ? fresh : search.coupons;
  const real = pool.filter((coupon) => coupon.origin !== "guess");
  const guesses = pool.filter((coupon) => coupon.origin === "guess");
  const out: string[] = [];
  const pushUnique = (code: string) => {
    const trimmed = code.trim();
    if (trimmed && !out.some((kept) => kept.toLowerCase() === trimmed.toLowerCase())) {
      out.push(trimmed);
    }
  };
  for (const code of savedCodes) {
    pushUnique(code);
  }
  for (const coupon of real) {
    pushUnique(coupon.code);
  }
  for (const coupon of guesses) {
    pushUnique(coupon.code);
  }
  return out;
}

export function tryRunning(progress: CouponTryProgress | null) {
  return (
    progress !== null &&
    (progress.status === "trying" || progress.status === "worked" || progress.status === "accepted" || progress.status === "failed")
  );
}

/** Store-wide coupon search and the Try all codes run for the tab `tabId`. */
export function useCoupons(tabId: number | undefined, url: string) {
  const store = siteDomain(url);
  const session = useSyncExternalStore(subscribeCoupons, () => readSession(store));
  const [field, setField] = useState<CouponField | null>(null);
  const tabRef = useRef(tabId);

  useEffect(() => { tabRef.current = tabId; }, [tabId]);

  useEffect(() => {
    setField(null);
    if (tabId === undefined || !store) return;
    let live = true;
    const check = () => {
      void detectCouponField(tabId)
        .then((next) => live && setField(next))
        .catch(() => live && setField(null));
    };
    check();
    const timers = FIELD_RECHECK_MS.map((ms) => window.setTimeout(check, ms));
    return () => {
      live = false;
      timers.forEach((timer) => window.clearTimeout(timer));
    };
  }, [tabId, url, store]);

  const find = useCallback((force: boolean) => {
    if (tabId !== undefined && store) void searchCoupons(store, tabId, force);
  }, [store, tabId]);

  const tryAll = useCallback((savedCodes: string[] = []) => {
    if (tabId === undefined || !session.search) return;
    void testCoupons(store, tabId, codesToTry(session.search, savedCodes), field?.currency ?? "");
  }, [session.search, store, tabId, field?.currency]);

  const findAndTry = useCallback((savedCodes: string[] = []) => {
    if (tabId === undefined || !store) return;
    void searchCoupons(store, tabId, false).then((result) => {
      // A cancelled search returns null even if its backend result arrived just after Stop.
      if (result && tabRef.current === tabId) {
        void testCoupons(store, tabId, codesToTry(result, savedCodes), field?.currency ?? "");
      }
    });
  }, [store, tabId, field?.currency]);

  const tryCode = useCallback((code: string): Promise<Coupon | null> => {
    if (tabId === undefined || !store) return Promise.resolve(null);
    return testCoupons(store, tabId, [code], field?.currency ?? "").then(
      (result) => result?.coupons.find((coupon) => coupon.code.toLowerCase() === code.toLowerCase()) ?? null,
    );
  }, [store, tabId, field?.currency]);

  const stop = useCallback(() => stopCoupons(store), [store]);

  const mark = useCallback((code: string, action: "tried" | "worked" | "failed") => {
    const merchant = session.searchProgress?.store || session.search?.store;
    if (!merchant) return;
    void setStoreCouponFeedback(merchant, code, action)
      .then((search) => writeSession(store, { search }))
      .catch((reason: unknown) => writeSession(store, { error: errorText(reason) }));
  }, [session.search, session.searchProgress, store]);

  return { ...session, store, field, find, tryAll, findAndTry, tryCode, cancel: stop, stop, mark };
}

export type CouponsState = ReturnType<typeof useCoupons>;
