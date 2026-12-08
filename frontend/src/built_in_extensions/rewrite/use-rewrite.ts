import { useCallback, useEffect, useRef, useState } from "react";
import { clipboardText, copyText, rewriteSettings, rewriteText, saveRewriteSettings } from "@/lib/browser-client";
import type { RewriteContext, RewriteSettings } from "@type/browser";
import { DEFAULT_REWRITE } from "./presets";

const COPIED_MS = 1600;

/** `setup`: no AI provider. `failed`: anything else. */
export type RewriteErrorKind = "setup" | "failed";

export type RewriteError = { kind: RewriteErrorKind; message: string };

function reasonText(reason: unknown, fallback: string) {
  if (typeof reason === "string" && reason.trim()) {
    return reason;
  }
  if (reason instanceof Error && reason.message) {
    return reason.message;
  }
  return fallback;
}

function rewriteError(reason: unknown): RewriteError {
  const message = reasonText(reason, "Couldn't rewrite that.");
  return { kind: /Settings, under AI/i.test(message) ? "setup" : "failed", message };
}

/** Fills the text from the clipboard and rewrites it with the chosen presets when sent. */
export function useRewrite() {
  const [presets, setPresets] = useState<RewriteSettings>(DEFAULT_REWRITE);
  const [source, setSource] = useState("");
  const [result, setResult] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<RewriteError | null>(null);
  const [copied, setCopied] = useState(false);
  const [ready, setReady] = useState(false);
  const [clipboardChanged, setClipboardChanged] = useState(false);
  const request = useRef(0);
  const copiedTimer = useRef<number | undefined>(undefined);
  /** The clipboard text last read or copied from here, so a new copy elsewhere stands out. */
  const lastClipboard = useRef("");

  const readClipboard = useCallback(
    () =>
      clipboardText()
        .catch(() => "")
        .then((text) => {
          lastClipboard.current = text;
          setClipboardChanged(false);
          return text;
        }),
    [],
  );

  useEffect(() => {
    const onFocus = () => {
      void clipboardText()
        .catch(() => "")
        .then((text) => setClipboardChanged(!!text.trim() && text !== lastClipboard.current));
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, []);

  useEffect(() => {
    let active = true;
    void Promise.all([rewriteSettings().catch(() => DEFAULT_REWRITE), readClipboard()]).then(([saved, text]) => {
      if (!active) {
        return;
      }
      setPresets(saved);
      setSource(text);
      setReady(true);
    });
    return () => {
      active = false;
      request.current += 1;
      window.clearTimeout(copiedTimer.current);
    };
  }, [readClipboard]);

  const choose = (patch: Partial<RewriteSettings>) => {
    const next = { ...presets, ...patch };
    if (next.formality === presets.formality && next.format === presets.format && next.model === presets.model) {
      return;
    }
    setPresets(next);
    void saveRewriteSettings(next).catch(() => undefined);
  };

  const send = (context: RewriteContext[]) => {
    if (!source.trim() || busy) {
      return;
    }
    const token = ++request.current;
    setError(null);
    setCopied(false);
    setBusy(true);
    void rewriteText(source, presets.formality, presets.format, presets.model, context)
      .then((reply) => {
        if (request.current === token) {
          setResult(reply);
        }
      })
      .catch((reason: unknown) => {
        if (request.current === token) {
          setResult("");
          setError(rewriteError(reason));
        }
      })
      .finally(() => {
        if (request.current === token) {
          setBusy(false);
        }
      });
  };

  const paste = () => {
    void readClipboard().then(setSource);
  };

  const copy = () => {
    if (!result) {
      return;
    }
    void copyText(result)
      .then(() => {
        lastClipboard.current = result;
        setClipboardChanged(false);
        setCopied(true);
        window.clearTimeout(copiedTimer.current);
        copiedTimer.current = window.setTimeout(() => setCopied(false), COPIED_MS);
      })
      .catch((reason: unknown) => setError({ kind: "failed", message: reasonText(reason, "Couldn't copy that.") }));
  };

  return { presets, source, setSource, result, busy, error, copied, ready, clipboardChanged, choose, send, paste, copy };
}
