export const DEFAULT_STATUS_ORDER = [
  "find",
  "ui-zoom-out",
  "ui-zoom-reset",
  "ui-zoom-in",
  "page-zoom-out",
  "page-zoom-reset",
  "page-zoom-in",
] as const;

export type StatusControl = (typeof DEFAULT_STATUS_ORDER)[number];

export function statusOrder(saved: readonly string[] = []): StatusControl[] {
  const known = saved.filter((id): id is StatusControl => DEFAULT_STATUS_ORDER.some(item => item === id));
  return [...new Set([...known, ...DEFAULT_STATUS_ORDER])];
}

/** Midpoints are measured before previewing so changing the layout can't move the drop targets. */
export function moveControl<T>(order: T[], from: number, midpoints: number[], x: number) {
  const to = midpoints.filter((mid, index) => index !== from && x > mid).length;
  if (from === to) return order;
  const next = order.slice();
  next.splice(from, 1);
  next.splice(to, 0, order[from]);
  return next;
}
