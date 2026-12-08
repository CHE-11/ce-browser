import { useCallback, useRef, useState, type ReactNode } from "react";
import { ChevronDown, FileText, LoaderCircle, Plus, StickyNote, TextSelect } from "lucide-react";
import { cn } from "@/lib/cn";
import { useDismiss } from "@/lib/use-dismiss";

type Props = {
  id: string;
  /** Title of the tab the popover opened on, or null when no readable page is open. */
  pageTitle: string | null;
  loading: "page" | "selection" | null;
  onNote: () => void;
  onPage: (selection: boolean) => void;
};

/** "Add context" button with a menu that opens below it, inside the popover. */
export function RewriteContextMenu({ id, pageTitle, loading, onNote, onPage }: Props) {
  const root = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const close = useCallback(() => setOpen(false), []);
  useDismiss(root, open, close);

  const choose = (action: () => void) => {
    action();
    close();
  };

  const noPage = pageTitle === null;
  return (
    <div
      id={id}
      ref={root}
      className="flex flex-col gap-1"
      onKeyDown={(event) => {
        if (event.key === "Escape" && open) {
          event.preventDefault();
          close();
        }
      }}
    >
      <button
        id={`${id}-button`}
        type="button"
        aria-haspopup="menu"
        aria-expanded={open}
        disabled={loading !== null}
        className={cn(
          "inline-flex h-7 items-center gap-1.5 self-start rounded-md px-2 text-xs font-medium text-zinc-300 hover:bg-zinc-800 hover:text-zinc-100 disabled:opacity-60",
          open && "bg-zinc-800 text-zinc-100",
        )}
        onClick={() => setOpen((value) => !value)}
      >
        {loading ? (
          <LoaderCircle id={`${id}-button-busy`} aria-hidden className="size-3.5 animate-spin" />
        ) : (
          <Plus id={`${id}-button-icon`} aria-hidden className="size-3.5" />
        )}
        {loading === "page" ? "Reading page…" : loading === "selection" ? "Reading selection…" : "Add context"}
        <ChevronDown id={`${id}-button-chevron`} aria-hidden className={cn("size-3.5 text-zinc-500", open && "rotate-180")} />
      </button>
      {open ? (
        <div id={`${id}-list`} role="menu" aria-label="Add context" className="flex flex-col rounded-lg border border-zinc-700 bg-zinc-950 p-1">
          <MenuItem
            id={`${id}-note`}
            icon={<StickyNote aria-hidden />}
            label="Note"
            hint="Who it's for, what to keep, or anything the AI should know"
            onClick={() => choose(onNote)}
          />
          <MenuItem
            id={`${id}-page`}
            icon={<FileText aria-hidden />}
            label="Current page"
            hint={noPage ? "Open a web page to use it" : pageTitle}
            disabled={noPage}
            onClick={() => choose(() => onPage(false))}
          />
          <MenuItem
            id={`${id}-selection`}
            icon={<TextSelect aria-hidden />}
            label="Selected text on page"
            hint={noPage ? "Open a web page to use it" : "What you highlighted on the page"}
            disabled={noPage}
            onClick={() => choose(() => onPage(true))}
          />
        </div>
      ) : null}
    </div>
  );
}

function MenuItem({
  id,
  icon,
  label,
  hint,
  disabled,
  onClick,
}: {
  id: string;
  icon: ReactNode;
  label: string;
  hint: string;
  disabled?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      id={id}
      type="button"
      role="menuitem"
      disabled={disabled}
      className="flex w-full items-center gap-2.5 rounded-md px-2 py-1.5 text-left hover:bg-zinc-800 disabled:cursor-not-allowed disabled:opacity-40 disabled:hover:bg-transparent"
      onClick={onClick}
    >
      <span id={`${id}-icon`} className="inline-flex size-4 shrink-0 items-center justify-center text-zinc-400 [&_svg]:size-4">
        {icon}
      </span>
      <span id={`${id}-text`} className="min-w-0 flex-1">
        <span id={`${id}-label`} className="block truncate text-xs text-zinc-100">
          {label}
        </span>
        <span id={`${id}-hint`} className="block truncate text-[11px] text-zinc-500">
          {hint}
        </span>
      </span>
    </button>
  );
}
