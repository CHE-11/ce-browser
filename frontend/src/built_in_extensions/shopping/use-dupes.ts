import { useCallback, useEffect, useRef, useState } from "react";
import { findDupes } from "@/lib/browser-client";
import type { ShoppingDupes } from "@type/browser";
import { errorText } from "../use-page-tool";
import { resetDealProgress } from "./use-deal-progress";

/** Keeps Find Dupes results when switching tabs and coming back to the same page. */
const dupesByUrl = new Map<string, ShoppingDupes>();
const busyUrls = new Set<string>();

/** Find Dupes for the tab `tabId`, whose page is `url`. */
export function useDupes(tabId: number | undefined, url: string) {
  const [dupes, setDupes] = useState<ShoppingDupes | null>(() => (url ? dupesByUrl.get(url) ?? null : null));
  const [busy, setBusy] = useState(() => (url ? busyUrls.has(url) : false));
  const [error, setError] = useState("");
  const urlRef = useRef(url);

  useEffect(() => {
    urlRef.current = url;
    setDupes(url ? dupesByUrl.get(url) ?? null : null);
    setBusy(url ? busyUrls.has(url) : false);
    setError("");
  }, [url]);

  const find = useCallback(
    (force: boolean) => {
      if (tabId === undefined || !url) {
        return;
      }
      const forUrl = url;
      busyUrls.add(forUrl);
      resetDealProgress(forUrl, "dupes");
      setBusy(true);
      setError("");
      void findDupes(tabId, force)
        .then((next) => {
          dupesByUrl.set(forUrl, next);
          if (urlRef.current === forUrl) {
            setDupes(next);
          }
        })
        .catch((reason: unknown) => {
          if (urlRef.current === forUrl) {
            setError(errorText(reason));
          }
        })
        .finally(() => {
          busyUrls.delete(forUrl);
          if (urlRef.current === forUrl) {
            setBusy(false);
          }
        });
    },
    [tabId, url],
  );

  return { dupes, busy, error, find };
}

export type DupesState = ReturnType<typeof useDupes>;
