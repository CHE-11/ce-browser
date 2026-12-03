import type { SavedGiftCard } from "@type/browser";
import { formatPrice } from "./format";

const addedFormat = new Intl.DateTimeFormat(undefined, { dateStyle: "medium" });

/** "Added Dec 2, 2026". */
export function addedLabel(addedAt: number) {
  return addedAt > 0 ? `Added ${addedFormat.format(new Date(addedAt))}` : "Added earlier";
}

/** Sum of the cards, one amount per currency, such as "$40.00 + €15.00". */
export function giftCardTotal(cards: SavedGiftCard[]) {
  const totals = new Map<string, number>();
  for (const card of cards) {
    totals.set(card.currency, (totals.get(card.currency) ?? 0) + card.amount);
  }
  return [...totals].map(([currency, amount]) => formatPrice(amount, currency)).join(" + ");
}

/** Reads "$1,234.50", "25" or "25,50" as a number. Null when it holds no amount. */
export function parseAmount(text: string) {
  const raw = text.replace(/[^\d.,]/g, "");
  if (!raw) {
    return null;
  }
  const decimalComma = !raw.includes(".") && /,\d{1,2}$/.test(raw);
  const normalized = decimalComma ? raw.replace(",", ".") : raw.replace(/,/g, "");
  const value = Number(normalized);
  return Number.isFinite(value) && value > 0 ? value : null;
}
