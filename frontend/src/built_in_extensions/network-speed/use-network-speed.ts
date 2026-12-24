import { useEffect, useState } from "react";
import { networkSpeed } from "@/lib/browser-client";
import { pollVisible } from "@/lib/visible-poll";
import { sameFields } from "@/lib/tab-render";
import type { NetworkSpeed } from "@type/browser";

const EMPTY: NetworkSpeed = {
  online: false,
  name: "",
  kind: "offline",
  downBps: 0,
  upBps: 0,
  linkBps: 0,
  signal: null,
  rttMs: null,
  pingMs: null,
  jitterMs: null,
  ipAddress: null,
  externalIp: null,
};

/** Polls the adapter about once a second. A sample already in flight is left to finish. */
export function useNetworkSpeed(enabled = true) {
  const [speed, setSpeed] = useState<NetworkSpeed>(EMPTY);

  useEffect(() => {
    if (!enabled) return;
    let gone = false;
    const stop = pollVisible(async () => {
      const next = await networkSpeed().catch(() => null);
      if (next && !gone) {
        setSpeed(previous => sameFields(previous, next) ? previous : next);
      }
    }, 1000);
    return () => {
      gone = true;
      stop();
    };
  }, [enabled]);

  return speed;
}
