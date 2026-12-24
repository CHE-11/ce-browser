import { useEffect, useRef, useState } from "react";
import { Check, ChevronRight, Plus, RotateCcw, ChevronDown } from "lucide-react";
import type { StatusWidget } from "@type/browser";
import { PopupFrame } from "@/components/PopupFrame";
import { useSettings, useTabs } from "@/lib/use-browser";
import { activateTab, closePopup, exitSplit, sleepOtherTabs, splitWith, swapSplit, sendUiCommand, openInSplit } from "@/lib/browser-client";
import { groups, layout, resetLayout, updateBar, widget, widgetName } from "@/lib/status-widgets";
import { cn } from "@/lib/cn";

const row = "flex w-full items-center gap-2 rounded px-2 py-1.5 text-left hover:bg-zinc-800 focus-visible:bg-zinc-800 disabled:opacity-40";
const heading = "px-2 pt-2 pb-1 text-[11px] font-semibold text-zinc-400";
const field = "rounded border border-zinc-700 bg-zinc-900 px-1 py-1 text-xs";

export function StatusBarContextMenu({ params }: { params: URLSearchParams }) {
  const settings = useSettings();
  const tabs = useTabs();
  const [selected, select] = useState(params.get("widget") ?? "");
  const [notes, setNotes] = useState<string>();
  const draft = useRef<string | undefined>(undefined);
  function saveDraft() {
    const value = draft.current;
    draft.current = undefined;
    if (value !== undefined) void updateBar(() => ({ statusNotes: value }));
  }
  useEffect(() => {
    if (notes === undefined) return;
    const timeout = window.setTimeout(saveDraft, 400);
    return () => window.clearTimeout(timeout);
  }, [notes]);
  useEffect(() => saveDraft, []);
  const items = settings ? layout(settings) : [];
  const current = items.find(item => item.id === selected);
  const mode = selected ? "customize" : params.get("mode") ?? "customize";
  const overflow = params.get("overflow")?.split(",") ?? [];
  const sleeping = tabs.windowTabs.filter(tab => tab.sleeping);
  function edit(fn: (list: StatusWidget[]) => StatusWidget[]) {
    void updateBar(s => ({ statusWidgets: fn(layout(s)) }));
  }
  function patch(id: string, values: Partial<StatusWidget>) {
    edit(list => list.map(item => item.id === id ? { ...item, ...values } : item));
  }
  function toggle(id: string) {
    edit(list => list.some(item => item.id === id)
      ? list.map(item => item.id === id ? { ...item, visibility: item.visibility === "hidden" ? widget(id).visibility : "hidden" } : item)
      : [...list, widget(id)]);
  }
  function action(id: string) {
    void closePopup().then(() => sendUiCommand(`status-action:${id}`));
  }
  function add(kind: string) {
    const id = kind + "-" + crypto.randomUUID();
    edit(list => [...list, widget(id)]);
    select(id);
  }
  function choices(ids: string[]) {
    return ids.map(id => {
      const item = items.find(w => w.id === id);
      const checked = !!item && item.visibility !== "hidden";
      return <div id={`widget-row-${id}`} key={id} className="flex">
        <button id={`widget-toggle-${id}`} role="menuitemcheckbox" aria-checked={checked} className={row} onClick={() => toggle(id)}>
          <Check className={cn("size-3.5 text-sky-400", !checked && "invisible")} />
          {widgetName(id)}
        </button>
        {item && <button id={`widget-options-${id}`} aria-label={`Configure ${widgetName(id)}`} className="rounded px-2 hover:bg-zinc-800" onClick={() => select(id)}><ChevronRight className="size-3.5" /></button>}
      </div>;
    });
  }
  const structural = selected.startsWith("space-") || selected.startsWith("line-");
  const titles: Record<string, string> = { notes: "Quick notes", split: "Split view", sleeping: "Sleeping tabs", overflow: "More widgets" };
  return <PopupFrame id="status-menu" width={316} maxHeight={560} ready={!!settings}>
    <div id="status-menu-body" className="p-2 text-xs">
      <h2 id="status-menu-title" className="px-2 py-2 text-sm font-semibold">{titles[mode] ?? "Customize status bar"}</h2>
      {mode === "notes" ? <textarea id="status-notes-editor" autoFocus placeholder="Notes for this profile" className={cn(field, "h-44 w-full resize-none p-2")}
        value={notes ?? settings?.statusNotes ?? ""} onChange={e => {
          const value = e.target.value;
          setNotes(value);
          draft.current = value;
        }} /> : mode === "split" ? tabs.split ? <>
          <button id="status-swap" className={row} onClick={() => void swapSplit().then(closePopup)}>Swap sides</button>
          <button id="status-exit" className={row} onClick={() => void exitSplit().then(closePopup)}>Exit split view</button>
        </> : <>
          <button id="status-new-split" className={row} onClick={() => void openInSplit("ce://newtab").then(closePopup)}>Open new tab beside this page</button>
          {tabs.tabs.filter(t => t.id !== tabs.activeId && !t.pinned).map(t => <button id={`split-tab-${t.id}`} key={t.id} className={cn(row, "block truncate")} onClick={() => void splitWith(t.id).then(closePopup)}>{t.title || t.url}</button>)}
        </> : mode === "sleeping" ? <>
          <button id="status-sleep-others" className={row} disabled={!tabs.activeId} onClick={() => void sleepOtherTabs(tabs.activeId!)}>Sleep other tabs</button>
          <p id="sleeping-count" className={heading}>{sleeping.length ? "Select a tab to wake it" : "No sleeping tabs"}</p>
          {sleeping.map(t => <button id={`wake-tab-${t.id}`} key={t.id} className={cn(row, "block truncate")} onClick={() => void activateTab(t.id).then(closePopup)}>{t.title || t.url}</button>)}
        </> : mode === "overflow" ? overflow.map(id => {
          const zoom = id === "ui" || id === "page";
          const value = id === "ui" ? settings?.uiZoom : Math.round((tabs.tabs.find(t => t.id === tabs.activeId)?.zoom ?? 1) * 100);
          const text = params.get(id);
          return <div id={`overflow-${id}`} key={id} className="flex items-center" onContextMenu={e => { e.preventDefault(); select(id); }}>
            {zoom ? <>
              <span id={`overflow-label-${id}`} className="flex-1 px-2">{widgetName(id)}</span>
              {["out", "reset", "in"].map((step, i) => <button id={`overflow-${id}-${step}`} key={step} className={cn(row, "w-auto")} onClick={() => action(id + "-zoom-" + step)}>{["−", value + "%", "+"][i]}</button>)}
            </> : <button id={`overflow-run-${id}`} className={cn(row, "justify-between")} disabled={params.getAll("disabled").includes(id)}
              onClick={() => /^(space|line)-/.test(id) ? select(id) : action(id)}>
              {widgetName(id)}
              {text && text !== widgetName(id) && <span id={`overflow-value-${id}`} className="max-w-32 truncate text-zinc-400">{text}</span>}
            </button>}
          </div>;
        }) : <>
        {current && <section id="widget-config" className="mb-2 space-y-1 rounded-md bg-zinc-950/60 p-2">
          <h3 id="widget-name" className="font-semibold text-sky-300">{widgetName(selected)}</h3>
          {!structural && <>
            <label id="widget-display-label" className="flex items-center justify-between">Display
              <select id="widget-display" className={field} value={current.display} onChange={e => patch(selected, { display: e.target.value as StatusWidget["display"] })}>
                <option id="show-both" value="both">Icon and text</option><option id="show-icon" value="icon">Icon only</option><option id="show-text" value="text">Text only</option>
              </select>
            </label>
            <label id="widget-visibility-label" className="flex items-center justify-between">Visibility
              <select id="widget-visibility" className={field} value={current.visibility} onChange={e => patch(selected, { visibility: e.target.value as StatusWidget["visibility"] })}>
                <option id="vis-always" value="always">Always show</option><option id="vis-active" value="active">When active</option><option id="vis-hidden" value="hidden">Hide</option>
              </select>
            </label>
          </>}
          {selected === "clock" && <label id="clock-format-label" className={row}><input id="clock-format" type="checkbox" checked={!!settings?.statusClock24} onChange={() => void updateBar(s => ({ statusClock24: !s.statusClock24 }))} />24-hour clock</label>}
          <div id="widget-position" className="flex gap-1">
            {[-1, 1].map(step => <button id={step < 0 ? "move-left" : "move-right"} key={step}
              className={cn(row, "justify-center bg-zinc-800/60")}
              disabled={current === (step < 0 ? items[0] : items[items.length - 1])}
              onClick={() => edit(list => {
                const i = list.findIndex(w => w.id === selected);
                if (i >= 0 && list[i + step]) [list[i], list[i + step]] = [list[i + step], list[i]];
                return list;
              })}>{step < 0 ? "Move left" : "Move right"}</button>)}
          </div>
          <button id="widget-remove" className={cn(row, "text-rose-300")} onClick={() => { edit(list => list.filter(w => w.id !== selected)); select(""); }}>Remove {widgetName(selected)}</button>
        </section>}
        <p id="status-hint" className="px-2 pb-2 text-zinc-400">Ctrl + drag widgets to rearrange them</p>
        <div id="status-list" className="max-h-64 overflow-y-auto border-y border-zinc-800">
          {Object.entries(groups).map(([group, entries]) => <section id={`status-group-${group}`} key={group}>
            <h3 id={`status-heading-${group}`} className={heading}>{group}</h3>{choices(Object.keys(entries))}
          </section>)}
          {choices(items.map(i => i.id).filter(id => /^(space|line)-/.test(id)))}
        </div>
        <button id="add-spacer" className={row} onClick={() => add("space")}><Plus className="size-3.5" />Add spacer</button>
        <button id="add-separator" className={row} onClick={() => add("line")}><Plus className="size-3.5" />Add separator</button>
        <button id="reset-status" className={row} onClick={() => { select(""); void updateBar(() => resetLayout); }}><RotateCcw className="size-3.5" />Reset layout</button>
        <button id="hide-status" className={row} onClick={() => void updateBar(() => ({ showStatusBar: false })).then(closePopup)}><ChevronDown className="size-3.5" />Hide status bar</button>
      </>}
    </div>
  </PopupFrame>;
}
