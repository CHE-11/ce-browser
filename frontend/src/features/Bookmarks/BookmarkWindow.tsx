import { memo, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { BookmarkNode } from "@type/browser";
import { bookmarkRange } from "@/lib/bookmark-window";
import { useSiteFavicons } from "@/lib/use-browser";
import { faviconKey } from "@/lib/format";

type Props = {
  id: string;
  nodes: BookmarkNode[];
  mode: "columns" | "list" | "cards" | "headlines" | "search";
  className?: string;
  folderId?: string;
  children: (node: BookmarkNode, index: number, icon: string) => ReactNode;
};

const heights = { columns: 32, list: 40, cards: 68, headlines: 32, search: 76 };
const positions = new Map<string, number>();

const Row = memo(function Row({ node, index, icon, render }: {
  node: BookmarkNode;
  index: number;
  icon: string;
  render: Props["children"];
}) {
  return render(node, index, icon);
});

export function BookmarkWindow({ id, nodes, mode, className, children, folderId }: Props) {
  const positionKey = mode === "columns" ? id : folderId ? mode + ":" + folderId : null;
  const ref = useRef<HTMLDivElement>(null);
  const measurements = useMemo(() => ({ sizes: new Map<number, number>(), columns: 0, step: 0 }), [nodes, mode]);
  const { sizes } = measurements;
  const [range, setRange] = useState({ start: 0, end: 40, before: 0, after: 0 });
  const visible = useMemo(() => nodes.slice(range.start, range.end), [nodes, range.start, range.end]);
  const urls = useMemo(() => visible.map(node => node.url), [visible]);
  const icons = useSiteFavicons(urls);

  useLayoutEffect(() => {
    const list = ref.current!;
    const scroller = list.closest<HTMLElement>("[data-bookmark-scroll]")!;
    const top = positionKey ? positions.get(positionKey) ?? 0 : 0;
    // Give a newly mounted, still short list enough height to restore deep scroll.
    if (top) list.style.minHeight = top + scroller.clientHeight + "px";
    scroller.scrollTop = top;
    const frame = requestAnimationFrame(() => { list.style.minHeight = ""; });
    return () => {
      cancelAnimationFrame(frame);
      const current = scroller.scrollTop;
      list.style.minHeight = "";
      if (!positionKey) return;
      if (positions.size >= 128) positions.delete(positions.keys().next().value!);
      positions.set(positionKey, current);
    };
  }, [positionKey]);

  useLayoutEffect(() => {
    const list = ref.current!;
    const scroller = list.closest<HTMLElement>("[data-bookmark-scroll]")!;
    let frame = 0;
    let columns = 1, step = 1;
    function update() {
      const top = Math.max(0, scroller.getBoundingClientRect().top - list.getBoundingClientRect().top);
      const next = bookmarkRange(nodes.length, columns, step, top, scroller.clientHeight, sizes);
      setRange(old => old.start === next.start && old.end === next.end &&
        old.before === next.before && old.after === next.after ? old : next);
    }
    function measure() {
      const style = getComputedStyle(list);
      const width = mode === "cards" ? style.gridTemplateColumns.split(" ").length : 1;
      const gap = parseFloat(style.rowGap) || 0;
      const unit = parseFloat(getComputedStyle(document.documentElement).fontSize) / 16;
      const sample = mode === "search" ? list.firstElementChild?.getBoundingClientRect().height : 0;
      const estimate = (sample || heights[mode] * unit) + gap;
      if (measurements.columns !== width || measurements.step !== estimate) sizes.clear();
      columns = measurements.columns = width;
      step = measurements.step = estimate;
      const rows = list.children;
      for (let i = 0; i < rows.length; i += columns) {
        let height = 0;
        for (let j = i; j < Math.min(i + columns, rows.length); j++) {
          height = Math.max(height, rows[j].getBoundingClientRect().height + gap);
        }
        const index = Math.floor((range.start + i) / columns);
        if (height <= gap) continue;
        if (Math.abs(height - step) > 0.5) sizes.set(index, height);
        else sizes.delete(index);
      }
      update();
    }
    const scroll = () => {
      if (!frame) frame = requestAnimationFrame(() => { frame = 0; update(); });
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(scroller);
    observer.observe(list);
    scroller.addEventListener("scroll", scroll, { passive: true });
    return () => {
      scroller.removeEventListener("scroll", scroll);
      observer.disconnect();
      cancelAnimationFrame(frame);
    };
  }, [nodes, mode, positionKey, sizes, measurements, range.start, range.end]);

  return (
    <div id={id} ref={ref} className={className} style={{ paddingTop: range.before, paddingBottom: range.after, overflowAnchor: "none" }}>
      {visible.map((node, i) => (
        <Row key={node.id} node={node} index={range.start + i} icon={icons[faviconKey(node.url) ?? ""] ?? ""} render={children} />
      ))}
    </div>
  );
}
