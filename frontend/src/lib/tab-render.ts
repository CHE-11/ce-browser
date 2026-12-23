/** Snapshots are immutable. Any new or changed field must invalidate a row. */
export function sameFields<T extends object>(a: T, b: T) {
  if (a === b) return true;
  const keys = Object.keys(a) as (keyof T)[];
  return keys.length === Object.keys(b).length &&
    keys.every((key) => Object.hasOwn(b, key) && Object.is(a[key], b[key]));
}

/** Keep unchanged row props stable across full native snapshots. */
export function reuseTabRows<T extends { id: number }>(previous: T[], next: T[]): T[] {
  const byId = new Map(previous.map(tab => [tab.id, tab]));
  let changed = previous.length !== next.length;
  const rows = next.map((tab, index) => {
    const old = byId.get(tab.id);
    const row = old && sameFields(old, tab) ? old : tab;
    if (row !== previous[index]) changed = true;
    return row;
  });
  return changed ? rows : previous;
}
