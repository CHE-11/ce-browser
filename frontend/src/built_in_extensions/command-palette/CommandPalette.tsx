import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { FuseResultMatch } from "fuse.js";
import { closePopup, createTab, searchHistory } from "@/lib/browser-client";
import { FavIcon } from "@/components/FavIcon";
import { PopupFrame } from "@/components/PopupFrame";
import { CHROME, metric, paletteHintClass, paletteInputClass, paletteRowClass } from "@/lib/chrome-metrics";
import { cn } from "@/lib/cn";
import { faviconKey } from "@/lib/format";
import { flattenBookmarks, useBookmarks, useExtensions, useHistory, useSettings, useSiteFavicons, useTabs } from "@/lib/use-browser";
import { createPaletteSearch, PALETTE_FILTERS, parsePaletteQuery } from "@/lib/paletteSearch";
import { usePaletteCommands } from "@/lib/usePaletteCommands";
import type { Hit, PaletteFilter } from "@/types/Palette";
import type { HistoryHit } from "@type/browser";

type Ranked = { hit: Hit; matches: readonly FuseResultMatch[] };

const MAX_HITS = 14;

/** Matched letters in bold. */
function Highlighted({ id, text, matches }: { id: string; text: string; matches: readonly FuseResultMatch[] }) {
  const ranges = matches.find((match) => match.key === "title")?.indices ?? [];
  if (ranges.length === 0) {
    return <span id={id}>{text}</span>;
  }
  const parts: ReactNode[] = [];
  let at = 0;
  ranges.forEach(([start, end], index) => {
    if (end - start < 1 && ranges.length > 1) {
      return;
    }
    if (start > at) {
      parts.push(text.slice(at, start));
    }
    parts.push(
      <mark id={`${id}-match-${index}`} key={index} className="bg-transparent font-semibold text-sky-300">
        {text.slice(start, end + 1)}
      </mark>,
    );
    at = end + 1;
  });
  parts.push(text.slice(at));
  return <span id={id}>{parts}</span>;
}

export function CommandPalette() {
  const snapshot = useTabs();
  const bookmarks = useBookmarks();
  const history = useHistory();
  const settings = useSettings();
  const { extensions } = useExtensions();
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState(0);
  const [textHits, setTextHits] = useState<HistoryHit[]>([]);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const commands = usePaletteCommands(snapshot, settings, extensions);

  const all = useMemo<Hit[]>(() => {
    const pages: Hit[] = [
      ...flattenBookmarks(bookmarks).map((bookmark) => ({
        id: `bookmark-${bookmark.id}`,
        title: bookmark.title || bookmark.url,
        hint: bookmark.url,
        iconUrl: bookmark.url,
        group: "Bookmark" as const,
        run: () => createTab(bookmark.url),
      })),
      ...history.slice(0, 200).map((item) => ({
        id: `history-${item.id}`,
        title: item.title || item.url,
        hint: item.url,
        group: "History" as const,
        run: () => createTab(item.url),
      })),
    ];
    return [...commands, ...pages];
  }, [commands, bookmarks, history]);

  const parsed = useMemo(() => parsePaletteQuery(query), [query]);
  const search = useMemo(() => createPaletteSearch(all, parsed.filter), [all, parsed.filter]);

  const ranked = useMemo<Ranked[]>(() => {
    const matched = search(parsed.text, MAX_HITS);
    const extra =
      parsed.filter && parsed.filter.group !== "History"
        ? []
        : textHits
            .filter((hit) => !matched.some((item) => item.hit.id === `history-${hit.id}`))
            .map((hit) => ({
              hit: {
                id: `history-${hit.id}`,
                title: hit.title || hit.url,
                hint: hit.snippet || hit.url,
                group: "History" as const,
                run: () => createTab(hit.url),
              },
              matches: [],
            }));
    return [...matched, ...extra].slice(0, MAX_HITS);
  }, [search, parsed.filter, parsed.text, textHits]);

  const siteIcons = useSiteFavicons(ranked.map((item) => item.hit.iconUrl));

  useEffect(() => {
    const needle = parsed.text;
    if ((parsed.filter && parsed.filter.group !== "History") || needle.length < 2) {
      setTextHits([]);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      void searchHistory(needle)
        .then((found) => {
          if (!cancelled) {
            setTextHits(found.filter((hit) => hit.snippet));
          }
        })
        .catch(() => {
          if (!cancelled) {
            setTextHits([]);
          }
        });
    }, 200);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [parsed.filter, parsed.text]);

  useEffect(() => {
    setSelected(0);
  }, [query]);

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  useEffect(() => {
    listRef.current?.querySelector<HTMLElement>(`[data-index="${selected}"]`)?.scrollIntoView({ block: "nearest" });
  }, [selected]);

  const choose = (hit: Hit | undefined) => {
    if (!hit) {
      return;
    }
    let pending: Promise<unknown>;
    try {
      pending = Promise.resolve(hit.run());
    } catch {
      pending = Promise.resolve();
    }
    if (!hit.replacesPopup) {
      void closePopup();
    }
    void pending.catch(() => undefined);
  };

  const chooseRef = useRef(choose);
  const rankedRef = useRef(ranked);
  const selectedRef = useRef(selected);
  chooseRef.current = choose;
  rankedRef.current = ranked;
  selectedRef.current = selected;

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Enter" || event.isComposing) {
        return;
      }
      event.preventDefault();
      chooseRef.current(rankedRef.current[selectedRef.current]?.hit);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  const applyFilter = (filter: PaletteFilter) => {
    const next = parsed.filter?.key === filter.key ? "" : `${filter.key} `;
    setQuery(next);
    requestAnimationFrame(() => {
      const input = inputRef.current;
      if (!input) {
        return;
      }
      input.focus();
      input.setSelectionRange(next.length, next.length);
    });
  };

  return (
    <PopupFrame id="command-palette" width={metric(settings?.commandPaletteWidth, CHROME.commandPaletteWidth)} maxHeight={2000} className="flex flex-col">
      <input
        id="command-palette-input"
        ref={inputRef}
        type="search"
        value={query}
        spellCheck={false}
        autoComplete="off"
        placeholder={parsed.filter ? `Search ${parsed.filter.label.toLowerCase()}` : "Search actions, tabs, settings, tools and bookmarks"}
        aria-label="Command palette"
        aria-controls="command-palette-list"
        aria-describedby="command-palette-filters"
        className={cn(paletteInputClass, "[&::-webkit-search-cancel-button]:hidden [&::-webkit-search-decoration]:hidden")}
        onChange={(event) => setQuery(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "ArrowDown") {
            event.preventDefault();
            setSelected((index) => (ranked.length === 0 ? 0 : (index + 1) % ranked.length));
          } else if (event.key === "ArrowUp") {
            event.preventDefault();
            setSelected((index) => (ranked.length === 0 ? 0 : (index - 1 + ranked.length) % ranked.length));
          } else if (event.key === "Escape") {
            void closePopup();
          }
        }}
      />
      <div id="command-palette-list" ref={listRef} role="listbox" aria-label="Results" className="max-h-93 overflow-y-auto p-1.5">
        {ranked.length === 0 ? (
          <div id="command-palette-empty" className="px-3 py-4 text-sm text-zinc-500">
            {parsed.filter ? `No matching ${parsed.filter.label.toLowerCase()}.` : "No matches."}
          </div>
        ) : (
          ranked.map(({ hit, matches }, index) => (
            <button
              id={`command-palette-${hit.id}`}
              key={hit.id}
              type="button"
              role="option"
              aria-selected={index === selected}
              data-index={index}
              className={cn(
                paletteRowClass,
                index === selected ? "bg-zinc-800" : "hover:bg-zinc-800/60",
              )}
              onMouseEnter={() => setSelected(index)}
              onClick={() => choose(hit)}
            >
              <span id={`command-palette-${hit.id}-group`} className="w-24 shrink-0 truncate text-[11px] uppercase tracking-wide text-zinc-500">
                {hit.group}
              </span>
              <span id={`command-palette-${hit.id}-title`} className="flex min-w-0 flex-1 items-center gap-2">
                {hit.iconUrl ? (
                  <FavIcon
                    id={`command-palette-${hit.id}-icon`}
                    url={hit.iconUrl}
                    src={hit.iconSrc || (siteIcons[faviconKey(hit.iconUrl) ?? ""] ?? null)}
                  />
                ) : null}
                <span id={`command-palette-${hit.id}-label`} className="min-w-0 truncate">
                  <Highlighted id={`command-palette-${hit.id}-text`} text={hit.title} matches={matches} />
                </span>
              </span>
              <span id={`command-palette-${hit.id}-hint`} className={paletteHintClass}>
                {hit.hint}
              </span>
            </button>
          ))
        )}
      </div>
      <div id="command-palette-filters" role="group" aria-label="Search filters" className="flex shrink-0 flex-wrap items-center justify-center gap-x-0.5 gap-y-0.5 border-t border-zinc-800 px-2 py-1">
        {PALETTE_FILTERS.map((filter) => {
          const active = parsed.filter?.key === filter.key;
          return (
            <button
              id={`command-palette-filter-${filter.key}`}
              key={filter.key}
              type="button"
              aria-pressed={active}
              className={cn(
                "flex items-center gap-1 rounded px-1 py-0.5 text-[10px]",
                active ? "bg-zinc-800 text-zinc-100" : "text-zinc-500 hover:bg-zinc-800/60 hover:text-zinc-300",
              )}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => applyFilter(filter)}
            >
              <kbd
                id={`command-palette-filter-${filter.key}-key`}
                className={cn(
                  "rounded border px-0.5 font-sans leading-none",
                  active ? "border-sky-800 bg-sky-950 text-sky-300" : "border-zinc-700 bg-zinc-800 text-zinc-300",
                )}
              >
                {filter.key}
              </kbd>
              <span id={`command-palette-filter-${filter.key}-label`}>{filter.label}</span>
            </button>
          );
        })}
      </div>
    </PopupFrame>
  );
}
