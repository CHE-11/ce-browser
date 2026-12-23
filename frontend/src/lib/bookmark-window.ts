import type { BookmarkNode, BookmarkTree } from "@type/browser";

export function indexBookmarks(tree: BookmarkTree | null) {
  const parents = new Map<string, { parentId: string; index: number }>();
  const paths = new Map<string, BookmarkNode[]>();
  const links: { node: BookmarkNode; folders: BookmarkNode[]; title: string; url: string }[] = [];
  function visit(node: BookmarkNode, ancestors: BookmarkNode[]) {
    if (node.url) {
      links.push({ node, folders: ancestors, title: node.title.toLowerCase(), url: node.url.toLowerCase() });
    } else if (!node.separator) {
      const path = [...ancestors, node];
      paths.set(node.id, path);
      node.children?.forEach((child, index) => {
        parents.set(child.id, { parentId: node.id, index });
        visit(child, path);
      });
    }
  }
  if (tree) {
    visit(tree.bar, []);
    visit(tree.other, []);
  }
  return {
    paths,
    parents,
    roots(ids: string[]) {
      const selected = new Set(ids);
      return ids.filter(id => {
        const parent = parents.get(id);
        return !parent || !paths.get(parent.parentId)?.some(folder => selected.has(folder.id));
      });
    },
    search(query: string) {
      const needle = query.trim().toLowerCase();
      return needle && tree ? links.filter(link => link.title.includes(needle) || link.url.includes(needle)) : null;
    },
  };
}

// Offsets include the inter-row gap. Only exceptions to the ordinary row
// height (e.g. a labeled separator) need to be retained.
export function bookmarkRange(count: number, columns: number, step: number, top: number, height: number, sizes: Map<number, number>) {
  const rows = Math.ceil(count / columns);
  const offset = (row: number) => {
    let y = row * step;
    for (const [index, size] of sizes) if (index < row) y += size - step;
    return y;
  };
  const locate = (y: number) => {
    let low = 0, high = rows;
    while (low < high) {
      const mid = (low + high) >>> 1;
      if (offset(mid + 1) <= y) low = mid + 1;
      else high = mid;
    }
    return low;
  };
  const first = Math.max(0, locate(top) - 8);
  const end = Math.min(rows, locate(top + height) + 9);
  return {
    start: first * columns,
    end: Math.min(count, end * columns),
    before: offset(first),
    after: offset(rows) - offset(end),
  };
}
