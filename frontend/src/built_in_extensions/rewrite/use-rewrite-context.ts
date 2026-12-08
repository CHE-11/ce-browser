import { useState } from "react";
import { rewritePageContext } from "@/lib/browser-client";
import type { RewriteContext } from "@type/browser";

export type ContextItem = RewriteContext & { id: number };

function reasonText(reason: unknown, fallback: string) {
  if (typeof reason === "string" && reason.trim()) {
    return reason;
  }
  if (reason instanceof Error && reason.message) {
    return reason.message;
  }
  return fallback;
}

let nextId = 1;

/** Context the user attaches to a rewrite: notes they type, the page, or text selected on it. */
export function useRewriteContext(tabId: number | null) {
  const [items, setItems] = useState<ContextItem[]>([]);
  const [loading, setLoading] = useState<"page" | "selection" | null>(null);
  const [error, setError] = useState("");
  const [focusId, setFocusId] = useState<number | null>(null);

  const addNote = () => {
    const id = nextId++;
    setError("");
    setItems((current) => [...current, { id, kind: "note", label: "Note", text: "" }]);
    setFocusId(id);
  };

  const addPage = (selection: boolean) => {
    if (tabId === null || loading) {
      return;
    }
    setError("");
    setLoading(selection ? "selection" : "page");
    void rewritePageContext(tabId, selection)
      .then((context) => {
        const item = { ...context, id: nextId++ };
        // One copy of the page is enough. Each selection is kept, since it may be a different passage.
        setItems((current) => [...current.filter((entry) => selection || entry.kind !== "page"), item]);
      })
      .catch((reason: unknown) => setError(reasonText(reason, "Couldn't read this page.")))
      .finally(() => setLoading(null));
  };

  const update = (id: number, text: string) => {
    setItems((current) => current.map((item) => (item.id === id ? { ...item, text } : item)));
  };

  const remove = (id: number) => {
    setItems((current) => current.filter((item) => item.id !== id));
  };

  const payload = (): RewriteContext[] =>
    items.filter((item) => item.text.trim()).map(({ kind, label, text }) => ({ kind, label, text }));

  return { items, loading, error, focusId, addNote, addPage, update, remove, payload };
}
