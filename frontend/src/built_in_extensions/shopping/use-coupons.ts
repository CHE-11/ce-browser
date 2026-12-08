import { useCallback, useEffect, useRef, useState } from "react";
import {
  cancelCouponTry,
  cancelShoppingSearch,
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
  /** Live top coupons streamed while search runs. */
  liveCoupons: Coupon[];
};

/** Survives tab switches in the shopping panel so Find Coupons can finish in the background. */
const sessions = new Map<string, StoreSession>();

function emptySession(): StoreSession {
  return { search: null, busy: false, error: "", searchProgress: null, searchLog: [], liveCoupons: [] };
}

function readSession(store: string): StoreSession {
  return sessions.get(store) ?? emptySession();
}

function writeSession(store: string, patch: Partial<StoreSession>) {
  sessions.set(store, { ...readSession(store), ...patch });
}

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
  const initial = store ? readSession(store) : emptySession();
  const [search, setSearch] = useState<CouponSearch | null>(initial.search);
  const [busy, setBusy] = useState(initial.busy);
  const [trying, setTrying] = useState(false);
  const [error, setError] = useState(initial.error);
  const [progress, setProgress] = useState<CouponTryProgress | null>(null);
  const [field, setField] = useState<CouponField | null>(null);
  const [searchProgress, setSearchProgress] = useState<CouponSearchProgress | null>(initial.searchProgress);
  const [searchLog, setSearchLog] = useState<CouponSearchProgress[]>(initial.searchLog);
  const [liveCoupons, setLiveCoupons] = useState<Coupon[]>(initial.liveCoupons);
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
    setLiveCoupons(cached.liveCoupons);
  }, [store]);

  useEffect(() => {
    const listen = onCouponSearchProgress((next) => {
      if (!next.store) {
        return;
      }
      const prior = readSession(next.store);
      const detailed = Boolean(next.outcome || next.query || next.pageUrl || next.resultUrls?.length);
      const searchLog = detailed ? [...prior.searchLog, next].slice(-SEARCH_LOG_LIMIT) : prior.searchLog;
      const nextLive = next.foundCoupons && next.foundCoupons.length > 0 ? next.foundCoupons : prior.liveCoupons;
      writeSession(next.store, { searchProgress: next, searchLog, liveCoupons: nextLive });
      if (next.store !== storeRef.current) {
        return;
      }
      setSearchProgress(next);
      if (detailed) {
        setSearchLog(searchLog);
      }
      if (next.foundCoupons && next.foundCoupons.length > 0) {
        setLiveCoupons(next.foundCoupons);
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

  const runTryCodes = useCallback(
    (forTab: number, forStore: string, codes: string[], keepSearchOnStore: boolean) => {
      if (codes.length === 0 || trying) {
        return Promise.resolve<CouponSearch | null>(null);
      }
      setTrying(true);
      setError("");
      setProgress({
        tabId: forTab,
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
      return tryCoupons(forTab, codes)
        .then((result) => {
          const resultStore = result.store || forStore;
          if (!keepSearchOnStore || readSession(resultStore).search) {
            writeSession(resultStore, { search: result, error: "" });
            if (storeRef.current === resultStore) {
              setSearch(result);
              setError("");
            }
          }
          return result;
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
    [field?.currency, trying],
  );

  const find = useCallback(
    (force: boolean) => {
      if (tabId === undefined || !store) {
        return;
      }
      const forStore = store;
      writeSession(forStore, { busy: true, error: "", searchProgress: null, searchLog: [], liveCoupons: [] });
      setBusy(true);
      setError("");
      setSearchProgress(null);
      setSearchLog([]);
      setLiveCoupons([]);
      void findCoupons(tabId, force)
        .then((result) => {
          writeSession(result.store || forStore, {
            search: result,
            busy: false,
            error: "",
            searchProgress: null,
            liveCoupons: [],
          });
          if (storeRef.current === (result.store || forStore)) {
            setSearch(result);
            setBusy(false);
            setError("");
            setSearchProgress(null);
            setLiveCoupons([]);
          }
        })
        .catch((reason: unknown) => {
          const message = errorText(reason);
          const stopped = message === "stopped";
          writeSession(forStore, { busy: false, error: stopped ? "" : message, liveCoupons: [] });
          if (storeRef.current === forStore) {
            setBusy(false);
            setError(stopped ? "" : message);
            setLiveCoupons([]);
          }
        });
    },
    [store, tabId],
  );

  const tryAll = useCallback(
    (savedCodes: string[] = []) => {
      if (tabId === undefined || !search || trying) {
        return;
      }
      const codes = codesToTry(search, savedCodes);
      void runTryCodes(tabId, search.store, codes, false);
    },
    [runTryCodes, search, tabId, trying],
  );

  const findAndTry = useCallback(
    (savedCodes: string[] = []) => {
      if (tabId === undefined || !store || busy || trying) {
        return;
      }
      const forTab = tabId;
      const forStore = store;
      writeSession(forStore, { busy: true, error: "", searchProgress: null, searchLog: [], liveCoupons: [] });
      setBusy(true);
      setError("");
      setSearchProgress(null);
      setSearchLog([]);
      setLiveCoupons([]);
      void findCoupons(forTab, false)
        .then((result) => {
          const resultStore = result.store || forStore;
          writeSession(resultStore, {
            search: result,
            busy: false,
            error: "",
            searchProgress: null,
            liveCoupons: [],
          });
          if (storeRef.current === resultStore) {
            setSearch(result);
            setBusy(false);
            setError("");
            setSearchProgress(null);
            setLiveCoupons([]);
          }
          const codes = codesToTry(result, savedCodes);
          if (codes.length > 0 && tabRef.current === forTab) {
            void runTryCodes(forTab, resultStore, codes, false);
          }
        })
        .catch((reason: unknown) => {
          const message = errorText(reason);
          const stopped = message === "stopped";
          writeSession(forStore, { busy: false, error: stopped ? "" : message, liveCoupons: [] });
          if (storeRef.current === forStore) {
            setBusy(false);
            setError(stopped ? "" : message);
            setLiveCoupons([]);
          }
        });
    },
    [busy, runTryCodes, store, tabId, trying],
  );

  /** Tries one code on the page, such as a saved one. Resolves with how that code did. */
  const tryCode = useCallback(
    (code: string): Promise<Coupon | null> => {
      if (tabId === undefined || trying) {
        return Promise.resolve(null);
      }
      return runTryCodes(tabId, store, [code], true).then(
        (result) => result?.coupons.find((coupon) => coupon.code.toLowerCase() === code.toLowerCase()) ?? null,
      );
    },
    [runTryCodes, store, tabId, trying],
  );

  const cancel = useCallback(() => {
    void cancelCouponTry();
  }, []);

  const stop = useCallback(() => {
    if (!store) {
      return;
    }
    void cancelShoppingSearch("coupons", store);
  }, [store]);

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

  return {
    store,
    search,
    busy,
    trying,
    error,
    progress,
    field,
    searchProgress,
    searchLog,
    liveCoupons,
    find,
    tryAll,
    findAndTry,
    tryCode,
    cancel,
    stop,
    mark,
  };
}

export type CouponsState = ReturnType<typeof useCoupons>;
