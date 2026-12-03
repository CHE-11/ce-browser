import { useState, type FormEvent, type KeyboardEvent } from "react";
import { Button } from "@/components/Button";
import type { SavedCoupon, SavedGiftCard } from "@type/browser";
import { errorText } from "../use-page-tool";
import { parseAmount } from "./wallet-format";

export type SavedFormState =
  | { mode: "coupon"; item?: SavedCoupon; code?: string }
  | { mode: "giftCard"; item?: SavedGiftCard };

export type SavedFormValues =
  | { mode: "coupon"; id?: string; domain: string; code: string; notes: string }
  | { mode: "giftCard"; id?: string; domain: string; amount: number; currency: string; notes: string };

const fieldClass =
  "h-8 w-full rounded-md border border-zinc-700 bg-zinc-950 px-2 text-sm text-zinc-100 outline-none placeholder:text-zinc-600 focus:border-sky-500";

/** Adds or edits a saved coupon or gift card in place, inside the narrow docked panel. */
export function SavedItemForm({
  id,
  form,
  defaultDomain,
  onSubmit,
  onClose,
}: {
  id: string;
  form: SavedFormState;
  defaultDomain: string;
  /** Rejects with the reason when the backend refuses the values. */
  onSubmit: (values: SavedFormValues) => Promise<unknown>;
  onClose: () => void;
}) {
  const coupon = form.mode === "coupon" ? form.item : undefined;
  const card = form.mode === "giftCard" ? form.item : undefined;
  const editing = Boolean(form.item);
  const [domain, setDomain] = useState(form.item?.domain ?? defaultDomain);
  const [code, setCode] = useState(coupon?.code ?? (form.mode === "coupon" ? form.code ?? "" : ""));
  const [amount, setAmount] = useState(card ? String(card.amount) : "");
  const [currency, setCurrency] = useState(card?.currency ?? "");
  const [notes, setNotes] = useState(form.item?.notes ?? "");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  const submit = (event?: FormEvent) => {
    event?.preventDefault();
    if (busy) {
      return;
    }
    let values: SavedFormValues;
    if (form.mode === "coupon") {
      if (!code.trim()) {
        setError("Enter a coupon code.");
        return;
      }
      values = { mode: "coupon", id: coupon?.id, domain, code, notes };
    } else {
      const parsed = parseAmount(amount);
      if (parsed === null) {
        setError("Enter an amount above zero.");
        return;
      }
      values = { mode: "giftCard", id: card?.id, domain, amount: parsed, currency, notes };
    }
    setBusy(true);
    setError("");
    onSubmit(values)
      .then(onClose)
      .catch((reason: unknown) => {
        setError(errorText(reason));
        setBusy(false);
      });
  };

  const onKeyDown = (event: KeyboardEvent<HTMLFormElement>) => {
    if (event.key === "Escape") {
      event.preventDefault();
      onClose();
    } else if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      submit();
    }
  };

  const title = form.mode === "coupon" ? (editing ? "Edit coupon" : "Save a coupon") : editing ? "Edit gift card" : "Save a gift card";

  return (
    <form id={id} className="flex flex-col gap-2 rounded-md bg-zinc-900 p-2 ring-1 ring-inset ring-zinc-700" onSubmit={submit} onKeyDown={onKeyDown}>
      <h3 id={`${id}-title`} className="text-xs font-semibold uppercase tracking-wide text-zinc-400">
        {title}
      </h3>
      {form.mode === "coupon" ? (
        <label id={`${id}-code-label`} className="flex flex-col gap-1 text-xs text-zinc-400" htmlFor={`${id}-code`}>
          Code
          <input
            id={`${id}-code`}
            className={`${fieldClass} font-mono`}
            value={code}
            maxLength={64}
            spellCheck={false}
            autoComplete="off"
            placeholder="SAVE20"
            autoFocus
            onChange={(event) => setCode(event.target.value.replace(/\s/g, ""))}
          />
        </label>
      ) : (
        <div id={`${id}-money`} className="flex gap-2">
          <label id={`${id}-amount-label`} className="flex min-w-0 flex-1 flex-col gap-1 text-xs text-zinc-400" htmlFor={`${id}-amount`}>
            Amount
            <input
              id={`${id}-amount`}
              className={fieldClass}
              value={amount}
              inputMode="decimal"
              autoComplete="off"
              placeholder="50.00"
              autoFocus
              onChange={(event) => setAmount(event.target.value)}
            />
          </label>
          <label id={`${id}-currency-label`} className="flex w-20 flex-col gap-1 text-xs text-zinc-400" htmlFor={`${id}-currency`}>
            Currency
            <input
              id={`${id}-currency`}
              className={`${fieldClass} uppercase`}
              value={currency}
              maxLength={3}
              spellCheck={false}
              autoComplete="off"
              placeholder="USD"
              onChange={(event) => setCurrency(event.target.value.replace(/[^a-z]/gi, "").toUpperCase())}
            />
          </label>
        </div>
      )}
      <label id={`${id}-notes-label`} className="flex flex-col gap-1 text-xs text-zinc-400" htmlFor={`${id}-notes`}>
        Notes
        <textarea
          id={`${id}-notes`}
          className={`${fieldClass} h-auto min-h-14 resize-y py-1.5`}
          value={notes}
          maxLength={500}
          rows={2}
          placeholder={form.mode === "coupon" ? "20% off shoes, ends in June" : "Birthday card from Sam"}
          onChange={(event) => setNotes(event.target.value)}
        />
      </label>
      <label id={`${id}-domain-label`} className="flex flex-col gap-1 text-xs text-zinc-400" htmlFor={`${id}-domain`}>
        Site
        <input
          id={`${id}-domain`}
          className={fieldClass}
          value={domain}
          spellCheck={false}
          autoComplete="off"
          placeholder="shop.com"
          onChange={(event) => setDomain(event.target.value)}
        />
      </label>
      {error ? (
        <p id={`${id}-error`} role="alert" className="text-xs text-amber-300">
          {error}
        </p>
      ) : null}
      <div id={`${id}-actions`} className="flex justify-end gap-2">
        <Button id={`${id}-cancel`} variant="ghost" size="sm" disabled={busy} onClick={onClose}>
          Cancel
        </Button>
        <Button id={`${id}-save`} type="submit" variant="primary" size="sm" disabled={busy}>
          {busy ? "Saving…" : "Save"}
        </Button>
      </div>
    </form>
  );
}
