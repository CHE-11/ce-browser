import { ChevronDown, ChevronsRight, Minus, Plus, Settings2 } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState, type PointerEvent, type RefObject } from "react";
import type { BrowserSettings, StatusWidget, TabInfo } from "@type/browser";
import { onBrowserCommand, openPopup, showNotice, zoomTab } from "@/lib/browser-client";
import { cn } from "@/lib/cn";
import { focusRing } from "@/lib/focus-ring";
import { useShortcutLabel } from "@/lib/use-browser";
import { clampZoom, DEFAULT_ZOOM, MAX_ZOOM, MIN_ZOOM, PAGE_ZOOM_LEVELS, ZOOM_STEP } from "@/lib/zoom";
import { layout, updateBar, widgetName, type WidgetId } from "@/lib/status-widgets";
import { useStatusWidgets } from "@/lib/use-status-widgets";
import { PageCaptureButton } from "@/built_in_extensions/page-capture/PageCaptureButton";
import { moveControl, statusOrder } from "./status-bar-order";

type Props = {
  barRef: RefObject<HTMLElement | null>;
  activeTab: TabInfo | undefined;
  settings: BrowserSettings;
  onFind: () => void;
};

const button = cn("inline-flex h-5 min-w-0 items-center justify-center gap-1 rounded px-1.5 hover:bg-zinc-800 hover:text-white disabled:opacity-50", focusRing, "focus-visible:ring-inset");
type Drag = { pointer: number; x: number; from: number; mids: number[]; original: string[] };

export function StatusBar({ barRef, activeTab, settings, onFind }: Props) {
  const shortcut = useShortcutLabel("toggle-status-bar");
  const bar = useRef<HTMLDivElement>(null);
  const drag = useRef<Drag | null>(null);
  const [preview, setPreview] = useState<string[]>();
  const [limit, setLimit] = useState(Infinity);
  const items = layout(settings);
  const controls = useStatusWidgets(items, settings, activeTab, onFind);
  const visible = items.filter(w => w.visibility === "always" || (w.visibility === "active" && controls[w.id as WidgetId]?.active));
  const order = preview ?? visible.map(w => w.id);
  const key = order.join(",");
  const overflow = order.slice(limit);
  function openOverflow(anchor: HTMLElement) {
    const params = new URLSearchParams({ mode: "overflow", overflow: overflow.join(",") });
    for (const id of overflow) {
      const control = controls[id as WidgetId];
      if (control && id !== "hover") params.set(id, control.text);
      if (control?.disabled) params.append("disabled", id);
    }
    void openPopup("status-bar", anchor, { params: params.toString() });
  }
  const page = Math.round((activeTab?.zoom ?? 1) * 100);

  useLayoutEffect(() => {
    const root = bar.current!;
    const children = [...root.children] as HTMLElement[];
    function measure() {
      if (drag.current) return;
      const widths = children.map(el => el.dataset.flex ? 16 : el.offsetWidth);
      const available = root.clientWidth;
      if (widths.reduce((a, b) => a + b, 0) <= available) return setLimit(Infinity);
      let used = parseFloat(getComputedStyle(root).fontSize) * 3;
      setLimit(widths.findIndex(width => (used += width) > available));
    }
    const observer = new ResizeObserver(measure);
    observer.observe(root);
    children.forEach(el => observer.observe(el));
    measure();
    return () => observer.disconnect();
  }, [key]);

  function cancel() {
    drag.current = null;
    setPreview(undefined);
  }

  useEffect(() => {
    function key(event: KeyboardEvent) {
      if (event.key === "Escape" || !event.ctrlKey) cancel();
    }
    const stop = onBrowserCommand(command => {
      if (!command.startsWith("status-action:")) return;
      const id = command.slice("status-action:".length);
      document.getElementById("status-" + id)?.click();
    });
    window.addEventListener("keydown", key, true);
    window.addEventListener("keyup", key, true);
    window.addEventListener("blur", cancel);
    return () => {
      void stop.then(unlisten => unlisten());
      window.removeEventListener("keydown", key, true);
      window.removeEventListener("keyup", key, true);
      window.removeEventListener("blur", cancel);
    };
  }, []);

  function begin(e: PointerEvent, index: number) {
    if (!e.ctrlKey || e.button !== 0 || !e.isPrimary) return;
    e.preventDefault();
    const root = bar.current!;
    root.setPointerCapture(e.pointerId);
    const mids = [...root.children].slice(0, limit).map(el => {
      const r = el.getBoundingClientRect();
      return r.left + r.width / 2;
    });
    drag.current = { pointer: e.pointerId, x: e.clientX, from: index, mids, original: order };
  }
  function move(e: PointerEvent) {
    const d = drag.current;
    if (!d || e.pointerId !== d.pointer) return;
    if (!e.ctrlKey) return cancel();
    if (!preview && Math.abs(e.clientX - d.x) < 4) return;
    setPreview(moveControl(d.original, d.from, d.mids, e.clientX));
  }
  function drop(e: PointerEvent) {
    const d = drag.current;
    cancel();
    if (!d || e.pointerId !== d.pointer || !e.ctrlKey || !preview || preview === d.original) return;
    void updateBar(s => {
      const list = layout(s);
      const byId = new Map(list.map(w => [w.id, w]));
      if (!preview.every(id => byId.has(id))) return null;
      let i = 0;
      return { statusWidgets: list.map(w => preview.includes(w.id) ? byId.get(preview[i++])! : w) };
    });
  }

  function zoomButtons(w: StatusWidget) {
    const ui = w.id === "ui";
    const value = ui ? settings.uiZoom : page;
    const name = ui ? "UI" : "Page";
    return statusOrder(settings.statusBarOrder).filter(id => id.startsWith(w.id + "-")).map(id => {
      const step = id.endsWith("out") ? -1 : id.endsWith("in") ? 1 : 0;
      const disabled = (!ui && (!activeTab || activeTab.url.startsWith("chrome-extension:"))) ||
        (step < 0 && value <= (ui ? MIN_ZOOM : PAGE_ZOOM_LEVELS[0])) ||
        (step > 0 && value >= (ui ? MAX_ZOOM : PAGE_ZOOM_LEVELS[PAGE_ZOOM_LEVELS.length - 1]));
      const label = (step ? step > 0 ? "Increase" : "Decrease" : "Reset") + " " + name + " zoom";
      return <button id={`status-${id}`} key={id} title={label} aria-label={label} aria-disabled={disabled}
        className={cn(button, "px-1", disabled && "opacity-45")} onClick={() => {
          if (disabled) return;
          if (ui) void updateBar(s => ({ uiZoom: step ? clampZoom(s.uiZoom + step * ZOOM_STEP) : DEFAULT_ZOOM }));
          else if (activeTab) void zoomTab(activeTab.id, step ? step > 0 ? "in" : "out" : "reset");
        }}>
        {!step ? value + "%" : w.display === "text" ? step > 0 ? "+" : "−" : step > 0 ? <Plus className="size-3" /> : <Minus className="size-3" />}
      </button>;
    });
  }

  function content(w: StatusWidget) {
    if (w.id.startsWith("space-")) return null;
    if (w.id.startsWith("line-")) return <span id={w.id} className="mx-1.5 h-3 w-px bg-zinc-600" />;
    const { icon: Icon, text, run, disabled } = controls[w.id as WidgetId];
    const title = widgetName(w.id) + (text ? " · " + text : "");
    if (w.id === "ui" || w.id === "page") return <>
      <span id={`status-${w.id}-label`} className="ml-1 flex items-center gap-1 text-zinc-400">
        {w.display !== "text" && <Icon className="size-3" />}{w.display !== "icon" && text}
      </span>{zoomButtons(w)}
    </>;
    return <button id={`status-${w.id}`} title={title} aria-label={title} aria-disabled={disabled}
      className={cn(button, "max-w-48", disabled && "opacity-50", w.id === "hover" && "w-full max-w-none justify-start text-zinc-400")}
      onClick={e => {
        if (!disabled) void Promise.resolve(run(e.currentTarget)).catch(err => showNotice(String(err)));
      }}>
      {w.display !== "text" && (w.id !== "hover" || text) && <Icon className="size-3 shrink-0" />}
      {w.display !== "icon" && <span id={`status-${w.id}-text`} className="truncate">{text}</span>}
    </button>;
  }

  return <footer id="status-bar" ref={barRef} aria-label="Browser status bar"
    className="relative flex min-h-5 shrink-0 items-center border-t border-zinc-800 bg-zinc-900 px-1 text-[0.625rem] leading-none whitespace-nowrap text-zinc-300 tabular-nums select-none"
    onContextMenu={e => {
      e.preventDefault();
      const id = (e.target as Element).closest<HTMLElement>("[data-widget]")?.dataset.widget ?? "";
      void openPopup("status-bar", { x: e.clientX, y: e.clientY }, { params: "widget=" + id });
    }}>
    {items.some(w => w.id === "screenshot" && w.visibility !== "hidden") && <PageCaptureButton statusOnly activeTab={activeTab} settings={settings} />}
    <div id="status-bar-controls" ref={bar} className={cn("flex min-w-0 flex-1 items-center overflow-hidden", overflow.length > 0 && "pr-7")}
      onPointerMove={move} onPointerUp={drop} onLostPointerCapture={cancel} onPointerCancel={cancel}
      onClickCapture={e => { if (e.ctrlKey) e.stopPropagation(); }}>
      {order.map((id, index) => {
        const item = items.find(w => w.id === id);
        if (!item) return null;
        const flex = id.startsWith("space-") || id === "hover";
        return <div id={`status-widget-${id}`} key={id} data-widget={id} data-flex={flex || undefined}
          data-overflow-anchor={index >= limit ? "status-more" : undefined}
          className={cn("flex h-5 shrink-0 items-center", flex && "min-w-[16px] flex-1", index >= limit && "invisible absolute left-0",
            preview && drag.current?.original[drag.current.from] === id && "bg-sky-500/20 text-sky-300")}
          onPointerDown={e => begin(e, index)}>{content(item)}</div>;
      })}
    </div>
    {overflow.length > 0 && <button id="status-more" className={cn(button, "absolute right-13 w-7 bg-zinc-900")} title="More widgets"
      onClick={e => openOverflow(e.currentTarget)}><ChevronsRight className="size-3" /></button>}
    <button id="status-customize" className={cn(button, "w-6")} title="Customize status bar" aria-label="Customize status bar"
      onClick={e => void openPopup("status-bar", e.currentTarget)}><Settings2 className="size-3" /></button>
    <button id="status-bar-hide" className={cn(button, "w-6 border-l border-zinc-700")}
      title={shortcut ? `Hide status bar (${shortcut})` : "Hide status bar"} aria-label="Hide status bar"
      onClick={() => void updateBar(() => ({ showStatusBar: false }))}><ChevronDown className="size-3" /></button>
  </footer>;
}
