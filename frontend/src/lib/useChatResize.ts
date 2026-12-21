import { useRef, useState, type KeyboardEvent, type PointerEvent } from "react";

export function useChatResize() {
  const panel = useRef<HTMLElement>(null);
  const drag = useRef<{ pointer: number; x: number; y: number } | null>(null);
  const [size, setSize] = useState<{ width: number; height: number }>();

  function resize(width: number, height: number) {
    const bounds = panel.current?.getBoundingClientRect();
    if (!bounds) return;
    setSize({
      width: Math.min(bounds.right - 16, Math.max(320, width)),
      height: Math.min(bounds.bottom - 16, Math.max(360, height)),
    });
  }

  const handle = {
    onPointerDown(event: PointerEvent<HTMLButtonElement>) {
      if (!panel.current || event.button !== 0 || drag.current) return;
      event.preventDefault();
      event.currentTarget.setPointerCapture(event.pointerId);
      const { width, height } = panel.current.getBoundingClientRect();
      drag.current = { pointer: event.pointerId, x: width + event.clientX, y: height + event.clientY };
    },
    onPointerMove(event: PointerEvent<HTMLButtonElement>) {
      const start = drag.current;
      if (start?.pointer === event.pointerId) resize(start.x - event.clientX, start.y - event.clientY);
    },
    onLostPointerCapture() {
      drag.current = null;
    },
    onKeyDown(event: KeyboardEvent<HTMLButtonElement>) {
      if (!panel.current || !event.key.startsWith("Arrow")) return;
      event.preventDefault();
      const { width, height } = panel.current.getBoundingClientRect();
      resize(
        width + (event.key === "ArrowLeft" ? 16 : event.key === "ArrowRight" ? -16 : 0),
        height + (event.key === "ArrowUp" ? 16 : event.key === "ArrowDown" ? -16 : 0),
      );
    },
    onDoubleClick: () => setSize(undefined),
  };

  return { panel, size, handle };
}
