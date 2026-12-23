import { invoke as tauriInvoke, type InvokeArgs, type InvokeOptions } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { recordIpc, traceStartup, recordBookmarkTime } from "./performance";

export { listen } from "@tauri-apps/api/event";

// Passage uses timing and outcome only. Never serialize payloads or failure messages.
export function invoke<T>(cmd: string, args?: InvokeArgs, options?: InvokeOptions): Promise<T> {
  if (traceStartup && !import.meta.env.DEV) recordIpc();
  if (traceStartup && cmd === "list_bookmarks") {
    const start = performance.now();
    return tauriInvoke<T>(cmd, args, options).finally(() => recordBookmarkTime(performance.now() - start));
  }
  if (!import.meta.env.DEV || cmd.startsWith("passage_")) return tauriInvoke<T>(cmd, args, options);
  recordIpc();
  const startedAt = Date.now();
  const finish = (ok: boolean) => {
    const entry = { name: cmd, webview: getCurrentWebview().label, kind: "invoke", startedAt, durationMs: Date.now() - startedAt, ok };
    void tauriInvoke("passage_record_ipc", { batch: [entry] }).catch(() => undefined);
  };
  return tauriInvoke<T>(cmd, args, options).then(
    (result) => { finish(true); return result; },
    (error: unknown) => { finish(false); throw error; },
  );
}
