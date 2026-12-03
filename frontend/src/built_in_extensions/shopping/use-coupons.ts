import { useCallback, useEffect, useRef, useState } from "react";
import {
  cancelCouponTry,
  detectCouponField,
  findCoupons,
  onCouponSearchProgress,
  onCouponTryProgress,
  setStoreCouponFeedback,
  tryCoupons,
} from "@/lib/browser-client";
import type { Coupon, CouponField, CouponSearch, CouponSearchProgress, CouponTryProgress } from "@type/browser";
import { errorText } from "../use-page-tool";
import { siteDomain } from "./format";

const FIELD_RECHECK_MS = [1500, 4000];
const RECENT_FAIL_MS = 24 * 60 * 60 * 1000;
const SEARCH_LOG_LIMIT = 40;

type StoreSession = {
  search: CouponSearch | null;
  busy: boolean;
  error: string;
  searchProgress: CouponSearchProgress | null;
  /** Finished search steps, oldest first. */
  searchLog: CouponSearchProgress[];
};

/** Survives tab switches in the shopping panel so Find Coupons can finish in the background. */
const sessions = new Map<string, StoreSession>();

function emptySession(): StoreSession {
  return { search: null, busy: false, error: "", searchProgress: null, searchLog: [] };
}

function readSession(store: string): StoreSession {
  return sessions.get(store) ?? emptySession();
}

function writeSession(store: string, patch: Partial<StoreSession>) {
  sessions.set(store, { ...readSession(store), ...patch });
}

/** Codes worth trying: everything except codes that failed on this store in the last day, unless all of them did. */
export function codesToTry(search: CouponSearch) {
  const now = Date.now();
  const fresh = search.coupons.filter((coupon) => !(coupon.failed && now - coupon.triedAt < RECENT_FAIL_MS));
  return (fresh.length > 0 ? fresh : search.coupons).map((coupon) => coupon.code);
}

export function tryRunning(progress: CouponTryProgress | null) {
  return progress !== null && (progress.status === "trying" || progress.status === "worked" || progress.status === "failed");
}

/** Store-wide coupon search and the Try all codes run for the tab `tabId`. */
export function useCoupons(tabId: number | undefined, url: string) {
  const store = siteDomain(url);
  const initial = store ? readSession(store) : emptySession();
  const [search, setSearch] = useState<CouponSearch | null>(initial.search);
  const [busy, setBusy] = useState(initial.busy);
  const [trying, setTrying] = useState(false);
  const [error, setError] = useState(initial.error);
  const [progress, setProgress] = useState<CouponTryProgress | null>(null);
  const [field, setField] = useState<CouponField | null>(null);
  const [searchProgress, setSearchProgress] = useState<CouponSearchProgress | null>(initial.searchProgress);
  const [searchLog, setSearchLog] = useState<CouponSearchProgress[]>(initial.searchLog);
  const tabRef = useRef(tabId);
  const storeRef = useRef(store);

  useEffect(() => {
    tabRef.current = tabId;
  }, [tabId]);

  useEffect(() => {
    storeRef.current = store;
    const cached = store ? readSession(store) : emptySession();
    setSearch(cached.search);
    setBusy(cached.busy);
    setError(cached.error);
    setSearchProgress(cached.searchProgress);
    setSearchLog(cached.searchLog);
  }, [store]);

  useEffect(() => {
    const listen = onCouponSearchProgress((next) => {
      if (!next.store) {
        return;
      }
      const prior = readSession(next.store);
      const searchLog = next.outcome ? [...prior.searchLog, next].slice(-SEARCH_LOG_LIMIT) : prior.searchLog;
      writeSession(next.store, { searchProgress: next, searchLog });
      if (next.store !== storeRef.current) {
        return;
      }
      setSearchProgress(next);
      if (next.outcome) {
        setSearchLog(searchLog);
      }
    });
    return () => {
      void listen.then((unlisten) => unlisten());
    };
  }, []);

  useEffect(() => {
    setProgress(null);
    setTrying(false);
  }, [tabId]);

  useEffect(() => {
    if (tabId === undefined || !store) {
      setField(null);
      return;
    }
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

  useEffect(() => {
    const listen = onCouponTryProgress((next) => {
      if (next.tabId === tabRef.current) {
        setProgress(next);
      }
    });
    return () => {
      void listen.then((unlisten) => unlisten());
    };
  }, []);

  const find = useCallback(
    (force: boolean) => {
      if (tabId === undefined || !store) {
        return;
      }
      const forStore = store;
      writeSession(forStore, { busy: true, error: "", searchProgress: null, searchLog: [] });
      setBusy(true);
      setError("");
      setSearchProgress(null);
      setSearchLog([]);
      void findCoupons(tabId, force)
        .then((result) => {
          writeSession(result.store || forStore, {
            search: result,
            busy: false,
            error: "",
            searchProgress: null,
          });
          if (storeRef.current === (result.store || forStore)) {
            setSearch(result);
            setBusy(false);
            setError("");
            setSearchProgress(null);
          }
        })
        .catch((reason: unknown) => {
          const message = errorText(reason);
          writeSession(forStore, { busy: false, error: message });
          if (storeRef.current === forStore) {
            setBusy(false);
            setError(message);
          }
        });
    },
    [store, tabId],
  );

  const tryAll = useCallback(() => {
    if (tabId === undefined || !search || trying) {
      return;
    }
    const codes = codesToTry(search);
    if (codes.length === 0) {
      return;
    }
    const forStore = search.store;
    setTrying(true);
    setError("");
    setProgress({
      tabId,
      index: 0,
      total: codes.length,
      code: codes[0],
      status: "trying",
      saving: null,
      bestCode: "",
      bestSaving: null,
      currency: field?.currency ?? "",
      message: "",
    });
    void tryCoupons(tabId, codes)
      .then((result) => {
        writeSession(result.store || forStore, { search: result, error: "" });
        if (storeRef.current === (result.store || forStore)) {
          setSearch(result);
          setError("");
        }
      })
      .catch((reason: unknown) => {
        const message = errorText(reason);
        writeSession(forStore, { error: message });
        if (storeRef.current === forStore) {
          setError(message);
        }
      })
      .finally(() => setTrying(false));
  }, [field?.currency, search, tabId, trying]);

  /** Tries one code on the page, such as a saved one. Resolves with how that code did. */
  const tryCode = useCallback(
    (code: string): Promise<Coupon | null> => {
      if (tabId === undefined || trying) {
        return Promise.resolve(null);
      }
      const forStore = store;
      setTrying(true);
      setError("");
      setProgress({
        tabId,
        index: 0,
        total: 1,
        code,
        status: "trying",
        saving: null,
        bestCode: "",
        bestSaving: null,
        currency: field?.currency ?? "",
        message: "",
      });
      return tryCoupons(tabId, [code])
        .then((result) => {
          const resultStore = result.store || forStore;
          // A store-wide search keeps its own codes; the saved code is only recorded on it.
          if (readSession(resultStore).search) {
            writeSession(resultStore, { search: result, error: "" });
            if (storeRef.current === resultStore) {
              setSearch(result);
            }
          }
          return result.coupons.find((coupon) => coupon.code.toLowerCase() === code.toLowerCase()) ?? null;
        })
        .catch((reason: unknown) => {
          const message = errorText(reason);
          writeSession(forStore, { error: message });
          if (storeRef.current === forStore) {
            setError(message);
          }
          return null;
        })
        .finally(() => setTrying(false));
    },
    [field?.currency, store, tabId, trying],
  );

  const cancel = useCallback(() => {
    void cancelCouponTry();
  }, []);

  const mark = useCallback(
    (code: string, action: "tried" | "worked" | "failed") => {
      if (!search) {
        return;
      }
      const forStore = search.store;
      void setStoreCouponFeedback(forStore, code, action)
        .then((result) => {
          writeSession(result.store || forStore, { search: result });
          if (storeRef.current === (result.store || forStore)) {
            setSearch(result);
          }
        })
        .catch((reason: unknown) => {
          const message = errorText(reason);
          writeSession(forStore, { error: message });
          if (storeRef.current === forStore) {
            setError(message);
          }
        });
    },
    [search],
  );

  return { store, search, busy, trying, error, progress, field, searchProgress, searchLog, find, tryAll, tryCode, cancel, mark };
}

export type CouponsState = ReturnType<typeof useCoupons>;
