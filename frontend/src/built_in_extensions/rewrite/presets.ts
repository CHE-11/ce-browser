import type { RewriteFormat, RewriteFormality, RewriteSettings } from "@type/browser";

export const DEFAULT_REWRITE: RewriteSettings = { formality: "business", format: "concise", model: "" };

export const FORMALITY_OPTIONS: { value: RewriteFormality; label: string }[] = [
  { value: "business", label: "Business" },
  { value: "formal", label: "Formal" },
  { value: "neutral", label: "Neutral" },
  { value: "informal", label: "Informal" },
];

export const FORMAT_OPTIONS: { value: RewriteFormat; label: string }[] = [
  { value: "concise", label: "Concise" },
  { value: "detailed", label: "Detailed" },
  { value: "bullets", label: "Bullets" },
  { value: "shorter", label: "Shorter" },
];
