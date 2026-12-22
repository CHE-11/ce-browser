/** Paths whose value changed between two JSON values, plus every ancestor of each. */
export function changedPaths(before: unknown, after: unknown, limit = 400): Set<string> {
  const found = new Set<string>();
  const visit = (left: unknown, right: unknown, path: string) => {
    if (found.size >= limit || Object.is(left, right)) {
      return;
    }
    const bothObjects = typeof left === "object" && typeof right === "object" && left !== null && right !== null && Array.isArray(left) === Array.isArray(right);
    if (!bothObjects) {
      markWithAncestors(found, path);
      return;
    }
    const leftRecord = left as Record<string, unknown>;
    const rightRecord = right as Record<string, unknown>;
    const keys = new Set([...Object.keys(leftRecord), ...Object.keys(rightRecord)]);
    for (const key of keys) {
      visit(leftRecord[key], rightRecord[key], joinPath(path, key));
    }
  };
  if (before !== undefined) {
    visit(before, after, "");
  }
  return found;
}

function markWithAncestors(found: Set<string>, path: string) {
  let current = path;
  while (true) {
    found.add(current);
    if (current === "") {
      return;
    }
    const cut = current.lastIndexOf(".");
    current = cut < 0 ? "" : current.slice(0, cut);
  }
}

export function joinPath(parent: string, key: string) {
  return parent === "" ? key : `${parent}.${key}`;
}

