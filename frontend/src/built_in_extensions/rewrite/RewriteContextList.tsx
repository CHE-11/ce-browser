import { FileText, StickyNote, TextSelect, X } from "lucide-react";
import type { ContextItem } from "./use-rewrite-context";

type Props = {
  id: string;
  items: ContextItem[];
  /** The note that was just added, which takes focus. */
  focusId: number | null;
  onChange: (id: number, text: string) => void;
  onRemove: (id: number) => void;
};

const ICONS = { note: StickyNote, page: FileText, selection: TextSelect };

/** Context attached to the rewrite. Notes are typed in place; page text is shown as a preview. */
export function RewriteContextList({ id, items, focusId, onChange, onRemove }: Props) {
  if (items.length === 0) {
    return null;
  }
  return (
    <ul id={id} aria-label="Context" className="flex flex-col gap-1.5">
      {items.map((item) => {
        const Icon = ICONS[item.kind];
        const itemId = `${id}-${item.id}`;
        return (
          <li id={itemId} key={item.id} className="rounded-lg border border-zinc-800 bg-zinc-950/60 px-2.5 py-1.5">
            <div id={`${itemId}-head`} className="flex items-center gap-1.5">
              <Icon id={`${itemId}-icon`} aria-hidden className="size-3.5 shrink-0 text-sky-300" />
              <span id={`${itemId}-label`} className="min-w-0 flex-1 truncate text-[11px] font-medium text-zinc-300">
                {item.label}
              </span>
              <button
                id={`${itemId}-remove`}
                type="button"
                aria-label={`Remove ${item.label}`}
                title="Remove"
                className="inline-flex size-5 shrink-0 items-center justify-center rounded text-zinc-500 hover:bg-zinc-800 hover:text-zinc-100"
                onClick={() => onRemove(item.id)}
              >
                <X id={`${itemId}-remove-icon`} aria-hidden className="size-3.5" />
              </button>
            </div>
            {item.kind === "note" ? (
              <textarea
                id={`${itemId}-input`}
                autoFocus={item.id === focusId}
                rows={2}
                value={item.text}
                placeholder="e.g. Replying to a customer who was double charged. Keep the refund amount."
                className="mt-1 max-h-32 min-h-10 w-full resize-y rounded-md border border-zinc-800 bg-zinc-950 px-2 py-1 text-xs leading-relaxed text-zinc-100 outline-none placeholder:text-zinc-600 focus:border-sky-500"
                onChange={(event) => onChange(item.id, event.target.value)}
              />
            ) : (
              <p id={`${itemId}-preview`} className="mt-0.5 line-clamp-2 whitespace-pre-wrap break-words text-[11px] text-zinc-500">
                {item.text}
              </p>
            )}
          </li>
        );
      })}
    </ul>
  );
}
