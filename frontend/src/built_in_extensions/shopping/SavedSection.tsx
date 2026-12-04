import { useEffect, useRef, useState } from "react";
import { Gift, TicketPercent } from "lucide-react";
import { Button } from "@/components/Button";
import { showWalletPrompt } from "@/lib/browser-client";
import type { Coupon } from "@type/browser";
import { errorText } from "../use-page-tool";
import { formatPrice } from "./format";
import { SavedCouponRow, SavedGiftCardRow } from "./SavedRows";
import { SavedItemForm, type SavedFormState, type SavedFormValues } from "./SavedItemForm";
import type { CouponsState } from "./use-coupons";
import type { WalletState } from "./use-wallet";
import { giftCardTotal } from "./wallet-format";

function tryResult(coupon: Coupon | null) {
  if (!coupon) {
    return "Couldn't try it here";
  }
  if (coupon.worked) {
    return coupon.saving ? `Worked, saves ${formatPrice(coupon.saving, coupon.currency)}` : "Worked";
  }
  return "Didn't apply";
}

/** Coupons and gift cards the user saved for the open site, with a form to add or edit them. */
export function SavedSection({
  id,
  host,
  tabId,
  wallet,
  coupons,
  formRequest,
}: {
  id: string;
  /** Site of the open page, without `www.`. */
  host: string;
  tabId: number | undefined;
  wallet: WalletState;
  coupons: CouponsState;
  /** Opens the add-coupon form each time it changes. */
  formRequest: number;
}) {
  const [form, setForm] = useState<SavedFormState | null>(null);
  const [tryingId, setTryingId] = useState("");
  const [results, setResults] = useState<Record<string, string>>({});
  const [previewError, setPreviewError] = useState("");
  const sectionRef = useRef<HTMLElement>(null);
  const count = wallet.coupons.length + wallet.giftCards.length;
  const canTry = Boolean(coupons.field?.found) && !coupons.trying && tabId !== undefined;

  useEffect(() => {
    if (formRequest > 0) {
      setForm({ mode: "coupon" });
      sectionRef.current?.scrollIntoView({ block: "nearest", behavior: "smooth" });
    }
  }, [formRequest]);

  useEffect(() => {
    setForm(null);
    setResults({});
    setPreviewError("");
  }, [host]);

  const submit = (values: SavedFormValues) =>
    values.mode === "coupon"
      ? wallet.saveCoupon({ id: values.id ?? null, domain: values.domain, code: values.code, notes: values.notes })
      : wallet.saveGiftCard({
          id: values.id ?? null,
          domain: values.domain,
          amount: values.amount,
          currency: values.currency,
          notes: values.notes,
        });

  const tryOne = (couponId: string, code: string) => {
    setTryingId(couponId);
    void coupons.tryCode(code).then((result) => {
      setResults((prior) => ({ ...prior, [couponId]: tryResult(result) }));
      setTryingId("");
    });
  };

  const preview = () => {
    if (tabId === undefined) {
      return;
    }
    setPreviewError("");
    void showWalletPrompt(tabId).catch((reason: unknown) => setPreviewError(errorText(reason)));
  };

  return (
    <section id={id} ref={sectionRef} className="flex flex-col gap-2">
      <div id={`${id}-divider`} className="h-px w-full bg-zinc-800" />
      <div id={`${id}-header`} className="mt-2 flex items-center gap-2">
        <h1 id={`${id}-title`} className="min-w-0 flex-1 truncate text-sm font-medium text-zinc-100" title={`Saved for ${host}`}>
          Saved for {host}
        </h1>
        <Button id={`${id}-add-coupon`} size="xs" variant="ghost" onClick={() => setForm({ mode: "coupon" })}>
          <TicketPercent id={`${id}-add-coupon-icon`} className="size-3.5" aria-hidden />
          Coupons
        </Button>
        <Button id={`${id}-add-gift-card`} size="xs" variant="ghost" onClick={() => setForm({ mode: "giftCard" })}>
          <Gift id={`${id}-add-gift-card-icon`} className="size-3.5" aria-hidden />
          Gift Cards
        </Button>
      </div>

      {form ? (
        <SavedItemForm
          key={`${form.mode}-${form.item?.id ?? "new"}-${formRequest}`}
          id={`${id}-form`}
          form={form}
          defaultDomain={host}
          onSubmit={submit}
          onClose={() => setForm(null)}
        />
      ) : null}

      {count === 0 && !form ? (
        <p id={`${id}-empty`} className="text-sm text-zinc-500">
          Nothing saved for this site. Save a coupon or gift card to be reminded next time.
        </p>
      ) : null}

      {wallet.coupons.length > 0 ? (
        <div id={`${id}-coupons`} className="flex flex-col gap-1">
          <h3 id={`${id}-coupons-title`} className="text-xs font-semibold uppercase tracking-wide text-zinc-500">
            {wallet.coupons.length === 1 ? "1 coupon" : `${wallet.coupons.length} coupons`}
          </h3>
          <ul id={`${id}-coupon-list`} className="flex flex-col gap-1">
            {wallet.coupons.map((coupon) => (
              <SavedCouponRow
                id={`${id}-coupon-${coupon.id}`}
                key={coupon.id}
                coupon={coupon}
                host={host}
                canTry={canTry}
                trying={tryingId === coupon.id}
                result={results[coupon.id] ?? ""}
                onTry={() => tryOne(coupon.id, coupon.code)}
                onEdit={() => setForm({ mode: "coupon", item: coupon })}
                onDelete={() => wallet.remove(coupon.id)}
              />
            ))}
          </ul>
        </div>
      ) : null}

      {wallet.giftCards.length > 0 ? (
        <div id={`${id}-gift-cards`} className="flex flex-col gap-1">
          <h3 id={`${id}-gift-cards-title`} className="flex items-center justify-between gap-2 text-xs font-semibold uppercase tracking-wide text-zinc-500">
            <span id={`${id}-gift-cards-count`}>{wallet.giftCards.length === 1 ? "1 gift card" : `${wallet.giftCards.length} gift cards`}</span>
            {wallet.giftCards.length > 1 ? (
              <span id={`${id}-gift-cards-total`} className="normal-case tracking-normal text-emerald-300">
                {giftCardTotal(wallet.giftCards)} total
              </span>
            ) : null}
          </h3>
          <ul id={`${id}-gift-card-list`} className="flex flex-col gap-1">
            {wallet.giftCards.map((card) => (
              <SavedGiftCardRow
                id={`${id}-gift-card-${card.id}`}
                key={card.id}
                card={card}
                host={host}
                onEdit={() => setForm({ mode: "giftCard", item: card })}
                onDelete={() => wallet.remove(card.id)}
              />
            ))}
          </ul>
        </div>
      ) : null}

      {count > 0 ? (
        <div id={`${id}-reminder`} className="flex items-center justify-between gap-2">
          <label id={`${id}-reminder-label`} className="flex items-center gap-2 text-xs text-zinc-400" htmlFor={`${id}-reminder-input`}>
            <input
              id={`${id}-reminder-input`}
              type="checkbox"
              className="accent-sky-500"
              checked={!wallet.muted}
              onChange={(event) => wallet.setMuted(!event.target.checked)}
            />
            Remind me when I open this site
          </label>
          <Button id={`${id}-preview`} variant="link" className="text-xs" disabled={tabId === undefined} onClick={preview}>
            Preview
          </Button>
        </div>
      ) : null}
      {previewError ? (
        <p id={`${id}-preview-error`} className="text-xs text-amber-300">
          {previewError}
        </p>
      ) : null}
    </section>
  );
}
