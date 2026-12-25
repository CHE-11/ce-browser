import { BOOKMARK_EDITOR_SIZE_OPTIONS } from "@/lib/bookmark-size";
import { cn } from "@/lib/cn";
import { focusRing } from "@/lib/focus-ring";
import type { BookmarkEditorSize } from "@type/browser";

type BookmarkEditorSizeToggleProps = {
  value: BookmarkEditorSize;
  onChange: (size: BookmarkEditorSize) => void;
};

export function BookmarkEditorSizeToggle({ value, onChange }: BookmarkEditorSizeToggleProps) {
  return (
    <div
      id="bookmark-editor-size"
      role="radiogroup"
      aria-label="Editor width"
      className="inline-flex shrink-0 gap-0.5 rounded-md border border-zinc-700 bg-zinc-950 p-0.5"
    >
      {BOOKMARK_EDITOR_SIZE_OPTIONS.map((option, index) => (
        <button
          id={`bookmark-editor-size-${option.value}`}
          key={option.value}
          type="button"
          role="radio"
          aria-checked={value === option.value}
          className={cn(
            "h-[1.75em] rounded px-[0.55em] text-[0.75em] font-medium text-zinc-400 transition-colors hover:text-zinc-100",
            focusRing,
            value === option.value && "bg-zinc-700 text-zinc-100",
          )}
          onClick={() => onChange(option.value)}
          onKeyDown={(event) => {
            if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") {
              return;
            }
            event.preventDefault();
            const step = event.key === "ArrowRight" ? 1 : -1;
            const nextIndex = (index + step + BOOKMARK_EDITOR_SIZE_OPTIONS.length) % BOOKMARK_EDITOR_SIZE_OPTIONS.length;
            const next = BOOKMARK_EDITOR_SIZE_OPTIONS[nextIndex].value;
            onChange(next);
            document.getElementById(`bookmark-editor-size-${next}`)?.focus();
          }}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}
