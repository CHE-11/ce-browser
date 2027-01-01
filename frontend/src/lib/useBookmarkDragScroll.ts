import { useCallback, useEffect, useRef, type DragEvent } from "react";

/** Keep scrolling the pane under a stationary drag, even as its rows are recycled. */
export function useBookmarkDragScroll() {
  const frame = useRef(0);
  const speed = useRef(0);
  const pane = useRef<HTMLElement | null>(null);

  const stop = useCallback(() => {
    cancelAnimationFrame(frame.current);
    frame.current = 0;
    pane.current = null;
  }, []);

  useEffect(() => {
    window.addEventListener("blur", stop);
    return () => {
      window.removeEventListener("blur", stop);
      stop();
    };
  }, [stop]);

  function track(event: DragEvent) {
    const target = event.target instanceof Element
      ? event.target.closest<HTMLElement>("[data-bookmark-scroll]")
      : null;
    if (!target || target.scrollHeight <= target.clientHeight) {
      stop();
      return false;
    }
    const { top, bottom, height } = target.getBoundingClientRect();
    const edge = Math.min(48, height / 3);
    const distance = Math.min(event.clientY - top, bottom - event.clientY);
    const down = event.clientY > top + height / 2;
    const remaining = down ? target.scrollHeight - target.clientHeight - target.scrollTop : target.scrollTop;
    if (distance >= edge || remaining < 1) {
      stop();
      return false;
    }

    speed.current = (down ? 1 : -1) * (100 + 700 * (1 - distance / edge));
    pane.current = target;
    if (!frame.current) {
      let last = performance.now();
      const tick = (now: number) => {
        const current = pane.current;
        if (!current?.isConnected) return stop();
        const elapsed = Math.min(40, Math.max(1, now - last));
        last = now;
        const before = current.scrollTop;
        current.scrollTop += Math.sign(speed.current) * Math.max(1, Math.abs(speed.current) * elapsed / 1000);
        if (current.scrollTop === before) return stop();
        frame.current = requestAnimationFrame(tick);
      };
      frame.current = requestAnimationFrame(tick);
    }
    return true;
  }

  return { track, stop };
}
