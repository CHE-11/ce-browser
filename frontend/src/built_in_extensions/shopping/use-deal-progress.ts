import { useSyncExternalStore } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { onDealSearchProgress } from "@/lib/browser-client";
import type { DealSearchProgress } from "@type/browser";

const LOG_LIMIT = 60;

export type DealSearchKind = DealSearchProgress["kind"];

export type DealProgress = {
  progress: DealSearchProgress | null;
  /** Finished search steps, oldest first. */
  log: DealSearchProgress[];
};

const EMPTY: DealProgress = { progress: null, log: [] };

/** Progress per search kind and page URL, kept across tab switches so a search can finish in the background. */
const sessions = new Map<string, DealProgress>();
const subscribers = new Set<() => void>();
let listening: Promise<UnlistenFn> | null = null;

function keyOf(kind: DealSearchKind, url: string) {
  return `${kind} ${url}`;
}

function notify() {
  subscribers.forEach((subscriber) => subscriber());
}

function subscribe(subscriber: () => void) {
  listening ??= onDealSearchProgress((next) => {
    if (!next.url) {
      return;
    }
    const key = keyOf(next.kind || "prices", next.url);
    const prior = sessions.get(key) ?? EMPTY;
    const log = next.outcome ? [...prior.log, next].slice(-LOG_LIMIT) : prior.log;
    sessions.set(key, { progress: next, log });
    notify();
  });
  subscribers.add(subscriber);
  return () => {
    subscribers.delete(subscriber);
  };
}

/** Clears the steps of an earlier search before a new one for `url` starts. */
export function resetDealProgress(url: string, kind: DealSearchKind = "prices") {
  sessions.set(keyOf(kind, url), EMPTY);
  notify();
}

/** Live and finished steps of the Compare Prices or Find Dupes search for `url`. */
export function useDealProgress(url: string, kind: DealSearchKind = "prices"): DealProgress {
  return useSyncExternalStore(subscribe, () => (url ? sessions.get(keyOf(kind, url)) ?? EMPTY : EMPTY));
}
