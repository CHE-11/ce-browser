import {
  cancelCouponTry, cancelShoppingSearch, findCoupons, onCouponSearchProgress,
  onCouponTryProgress, tryCoupons,
} from "@/lib/browser-client";
import type { Coupon, CouponSearch, CouponSearchProgress, CouponTryProgress } from "@type/browser";
import { errorText } from "../use-page-tool";

type Run = { tabId: number; stopped: boolean; started: boolean };
type StoreSession = {
  search: CouponSearch | null;
  busy: boolean;
  trying: boolean;
  stopping: boolean;
  error: string;
  progress: CouponTryProgress | null;
  searchProgress: CouponSearchProgress | null;
  searchLog: CouponSearchProgress[];
  liveCoupons: Coupon[];
  searchRun: Run | null;
  tryRun: Run | null;
};

const EMPTY: StoreSession = {
  search: null, busy: false, trying: false, stopping: false, error: "", progress: null,
  searchProgress: null, searchLog: [], liveCoupons: [], searchRun: null, tryRun: null,
};
// Key by the initiating page host; a hosted checkout may resolve to a different merchant.
const sessions = new Map<string, StoreSession>();
const subscribers = new Set<() => void>();
let searchListener: ReturnType<typeof onCouponSearchProgress> | undefined;
let tryListener: ReturnType<typeof onCouponTryProgress> | undefined;

export function readSession(store: string): StoreSession {
  return sessions.get(store) ?? EMPTY;
}

export function writeSession(store: string, patch: Partial<StoreSession>) {
  sessions.set(store, { ...readSession(store), ...patch });
  subscribers.forEach((subscriber) => subscriber());
}

export function subscribeCoupons(subscriber: () => void) {
  subscribers.add(subscriber);
  return () => { subscribers.delete(subscriber); };
}

// Keep listeners alive with the sessions, including while the panel is unmounted.
async function listen() {
  searchListener ??= onCouponSearchProgress((next) => {
    for (const [store, prior] of sessions) {
      if (prior.searchRun?.tabId !== next.tabId || prior.searchRun.stopped) continue;
      const detailed = Boolean(next.outcome || next.query || next.pageUrl || next.resultUrls?.length);
      writeSession(store, {
        searchProgress: next,
        searchLog: detailed ? [...prior.searchLog, next].slice(-40) : prior.searchLog,
        liveCoupons: next.foundCoupons ?? prior.liveCoupons,
      });
    }
  }).catch((error: unknown) => { searchListener = undefined; throw error; });
  tryListener ??= onCouponTryProgress((next) => {
    for (const [store, prior] of sessions) {
      if (prior.tryRun?.tabId !== next.tabId) continue;
      let search = prior.search;
      if (search && ["worked", "accepted", "failed"].includes(next.status)) {
        const now = Date.now();
        search = {
          ...search,
          coupons: search.coupons.map((coupon) => coupon.code.toLowerCase() !== next.code.toLowerCase() ? coupon : {
            ...coupon, worked: next.status === "worked", accepted: next.status === "accepted",
            failed: next.status === "failed", saving: next.saving, currency: next.currency,
            triedAt: now, testedAt: now,
          }),
        };
      }
      writeSession(store, { progress: next, search });
    }
  }).catch((error: unknown) => { tryListener = undefined; throw error; });
  await Promise.all([searchListener, tryListener]);
}

export async function searchCoupons(store: string, tabId: number, force: boolean): Promise<CouponSearch | null> {
  const prior = readSession(store);
  if (prior.busy || prior.trying) return null;
  const run: Run = { tabId, stopped: false, started: false };
  writeSession(store, {
    busy: true, stopping: false, error: "", searchRun: run, progress: null,
    searchProgress: null, searchLog: [], liveCoupons: [],
  });
  try {
    await listen();
    if (run.stopped) return null;
    run.started = true;
    const result = await findCoupons(tabId, force);
    if (run.stopped) return null;
    writeSession(store, { search: result, liveCoupons: [], searchProgress: null });
    return result;
  } catch (reason) {
    const message = errorText(reason);
    writeSession(store, { error: run.stopped || message === "stopped" ? "" : message });
    return null;
  } finally {
    // Keep streamed coupons when stopped or failed, so findings do not disappear.
    writeSession(store, { busy: false, stopping: false, searchRun: null });
  }
}

export async function testCoupons(store: string, tabId: number, codes: string[], currency: string): Promise<CouponSearch | null> {
  const prior = readSession(store);
  if (!codes.length || prior.busy || prior.trying) return null;
  const run: Run = { tabId, stopped: false, started: false };
  const search: CouponSearch = prior.search ?? {
    store, coupons: [], sources: [], summary: "", aiAvailable: true,
    checkedAt: 0, cached: false, searchNote: "", pagesRead: 0,
  };
  const coupons = [...search.coupons];
  for (const code of codes) {
    if (!coupons.some((coupon) => coupon.code.toLowerCase() === code.toLowerCase())) {
      coupons.push({ code, description: "", source: "", expiry: "", triedAt: 0, worked: false,
        failed: false, sources: 0, saving: null, currency, testedAt: 0 });
    }
  }
  writeSession(store, {
    trying: true, stopping: false, error: "", tryRun: run,
    search: { ...search, coupons }, liveCoupons: [],
    progress: { tabId, index: 0, total: codes.length, code: codes[0], status: "trying",
      saving: null, bestCode: "", bestSaving: null, currency, message: "" },
  });
  try {
    await listen();
    if (run.stopped) {
      writeSession(store, { progress: { ...readSession(store).progress!, status: "cancelled", message: "Stopped." } });
      return null;
    }
    run.started = true;
    const result = await tryCoupons(tabId, codes);
    writeSession(store, { search: result, liveCoupons: [] });
    return result;
  } catch (reason) {
    const message = errorText(reason);
    writeSession(store, { error: message, progress: { ...readSession(store).progress!, status: "error", message } });
    return null;
  } finally {
    writeSession(store, { trying: false, stopping: false, tryRun: null });
  }
}

export function stopCoupons(store: string) {
  const session = readSession(store);
  const run = session.searchRun ?? session.tryRun;
  if (!run || session.stopping) return;
  run.stopped = true;
  writeSession(store, { stopping: true });
  if (!run.started) return;
  const cancel = session.searchRun ? cancelShoppingSearch("coupons", store) : cancelCouponTry();
  void cancel.catch((reason: unknown) => {
    run.stopped = false;
    writeSession(store, { stopping: false, error: errorText(reason) });
  });
}
