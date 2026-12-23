import { useCallback, useEffect, useRef, useState } from "react";
import { Clapperboard, Volume2, VolumeX } from "lucide-react";
import { listMedia, setAllMediaMuted } from "@/lib/browser-client";
import { focusRing } from "@/lib/focus-ring";
import { cn } from "@/lib/cn";
import { useMediaPagesAvailable } from "@/lib/use-browser";
import { pollVisible } from "@/lib/visible-poll";
import { ToolButton } from "../ToolButton";

function useMediaItems() {
  const available = useMediaPagesAvailable();
  const [muted, setMuted] = useState<boolean | null>(null);
  const ticket = useRef(0);

  const refresh = useCallback(() => {
    const id = ++ticket.current;
    return listMedia().then((next) => {
      if (id === ticket.current) {
        setMuted(next.length ? next.every(item => item.muted) : null);
      }
      return next;
    });
  }, []);

  useEffect(() => {
    if (!available) {
      setMuted(null);
      return;
    }
    const stop = pollVisible(() => refresh().catch(() => undefined), 2000);
    return () => {
      ticket.current += 1;
      stop();
    };
  }, [available, refresh]);

  return { muted, refresh };
}

export function MediaHubButton() {
  const { muted, refresh } = useMediaItems();
  const [forced, setForced] = useState<boolean | null>(null);
  const allMuted = forced ?? muted ?? false;

  const toggleMute = () => {
    const next = !allMuted;
    setForced(next);
    void setAllMediaMuted(next)
      .then(() => refresh())
      .finally(() => setForced(null));
  };

  return (
    <ToolButton
      id="media-hub"
      label="Media"
      kind="media-hub"
      icon={<Clapperboard id="address-media-hub-icon" aria-hidden />}
      activeTab={undefined}
      needsPage={false}
      corner={
        muted !== null ? (
          <button
            id="address-media-hub-mute"
            type="button"
            title={allMuted ? "Unmute all" : "Mute all"}
            aria-label={allMuted ? "Unmute all" : "Mute all"}
            aria-pressed={allMuted}
            className={cn(
              "inline-flex size-4 items-center justify-center rounded-full bg-zinc-950 text-zinc-100 ring-1 ring-zinc-600 hover:bg-zinc-800 [&_svg]:size-3",
              focusRing,
            )}
            onPointerDown={(event) => event.stopPropagation()}
            onClick={(event) => {
              event.preventDefault();
              event.stopPropagation();
              toggleMute();
            }}
          >
            {allMuted ? (
              <VolumeX id="address-media-hub-mute-icon" aria-hidden />
            ) : (
              <Volume2 id="address-media-hub-mute-icon" aria-hidden />
            )}
          </button>
        ) : 
        null
      }
    />
  );
}
