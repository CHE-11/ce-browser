import { useEffect, useState } from "react";
import { Bot, LoaderCircle, MoveDiagonal2, Send, X } from "lucide-react";
import { Markdown } from "@/components/Markdown";
import { useChatResize } from "@/lib/useChatResize";
import { cn } from "@/lib/cn";
import { Button } from "@/components/Button";
import { ModelPicker } from "@/components/ModelPicker";
import { askAi, askBookmarks } from "@/lib/browser-client";

type Message = { role: "user" | "assistant"; text: string };

type CollectionChatProps =
  | { kind: "Boards"; context: string }
  | { kind: "Bookmarks"; summary: string; onResults: (count: number | null) => void };

function RunningSeconds({ startedAt }: { startedAt: number }) {
  const [seconds, setSeconds] = useState(0);
  useEffect(() => {
    const tick = () => setSeconds((performance.now() - startedAt) / 1000);
    tick();
    const interval = window.setInterval(tick, 100);
    return () => window.clearInterval(interval);
  }, [startedAt]);
  return <>{seconds.toFixed(1)}s</>;
}

export function CollectionChat(props: CollectionChatProps) {
  const { kind } = props;
  const resize = useChatResize();
  const [open, setOpen] = useState(false);
  const [model, setModel] = useState("");
  const [draft, setDraft] = useState("");
  const [messages, setMessages] = useState<Message[]>([]);
  const [timing, setTiming] = useState<{ startedAt: number } | { elapsedSeconds: number } | null>(null);
  const busy = timing !== null && "startedAt" in timing;
  const [error, setError] = useState("");

  const send = async () => {
    const question = draft.trim();
    if (!question || busy) return;
    const next = [...messages, { role: "user" as const, text: question }];
    setMessages(next);
    setDraft("");
    const start = performance.now();
    setTiming({ startedAt: start });
    setError("");
    const transcript = (props.kind === "Bookmarks" ? messages : next)
      .map((message) => `${message.role === "user" ? "User" : "Assistant"}: ${message.text}`).join("\n\n").slice(-3500);
    try {
      let reply: string;
      if (props.kind === "Bookmarks") {
        props.onResults(null);
        const answer = await askBookmarks(question, transcript, model);
        props.onResults(answer.resultCount);
        reply = answer.text;
      } else {
        const prompt = `You are a helpful assistant that answers questions about the user's ${kind}. Use only the supplied collection data. If the answer is not present, say so.\n\n${kind} data:\n${props.context.slice(0, 7000)}\n\nConversation:\n${transcript}\n\nAssistant:`;
        reply = await askAi(prompt, model);
      }
      setMessages([...next, { role: "assistant", text: reply }]);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setTiming({ elapsedSeconds: (performance.now() - start) / 1000 });
    }
  };

  return (
    <>
      <Button id={`${kind.toLowerCase()}-chat-toggle`} className="fixed bottom-4 right-4 z-30 shadow-lg" onClick={() => setOpen((value) => !value)}>
        <Bot aria-hidden className="size-4" /> Ask about {kind}
      </Button>
      {open ? (
        <section
          id={`${kind.toLowerCase()}-chat`}
          ref={resize.panel}
          aria-label={`Chat about ${kind}`}
          style={resize.size}
          className="fixed bottom-16 right-4 z-30 flex h-[min(32rem,75vh)] max-h-[calc(100vh-5rem)] w-96 max-w-[calc(100vw-2rem)] flex-col overflow-hidden rounded-xl border border-zinc-700 bg-zinc-950 shadow-2xl"
        >
          <header id={`${kind.toLowerCase()}-chat-header`} className="flex items-center gap-2 border-b border-zinc-800 px-3 py-2">
            {kind === "Bookmarks" && (
              <button
                id="bookmarks-chat-resize"
                type="button"
                aria-label="Resize bookmark chat with arrow keys"
                title="Drag to resize · Double-click to reset"
                className="-ml-2 grid size-7 touch-none cursor-nwse-resize place-items-center rounded text-zinc-400 hover:bg-zinc-800 hover:text-sky-300"
                {...resize.handle}
              >
                <MoveDiagonal2 aria-hidden className="size-4" />
              </button>
            )}
            <h2 id={`${kind.toLowerCase()}-chat-title`} className="flex-1 text-sm font-medium">Ask about {kind}</h2>
            <button aria-label="Close chat" className="rounded p-1 text-zinc-400 hover:bg-zinc-800" onClick={() => setOpen(false)}><X className="size-4" /></button>
          </header>
          {props.kind === "Bookmarks" && (
            <div id={`${kind.toLowerCase()}-chat-model-row`} className="flex max-h-[55%] shrink-0 flex-col border-b border-zinc-800 px-3 py-2">
              <label id={`${kind.toLowerCase()}-chat-model-label`} htmlFor={`${kind.toLowerCase()}-chat-model-button`} className="mb-1 block text-xs text-zinc-400">
                Model
              </label>
              <ModelPicker id={`${kind.toLowerCase()}-chat-model`} value={model} onChange={setModel} />
              <div id="bookmarks-chat-stats" className="mt-2 flex items-start justify-between gap-2 text-xs tabular-nums text-zinc-400">
                <p id="bookmarks-chat-summary" className="min-w-0" aria-live="polite">
                  {props.summary}
                </p>
                {timing && (
                  <span id="bookmarks-chat-elapsed" role="timer" aria-label="Elapsed time" className="shrink-0">
                    {busy ? <RunningSeconds startedAt={timing.startedAt} /> : `${timing.elapsedSeconds.toFixed(1)}s`}
                  </span>
                )}
              </div>
            </div>
          )}
          <div className="flex-1 space-y-3 overflow-y-auto p-3" aria-live="polite">
            {messages.length === 0 ? <p className="text-xs text-zinc-500">Ask a question about your saved {kind.toLowerCase()}.</p> : null}
            {messages.map((message, index) => {
              const id = `${kind.toLowerCase()}-chat-message-${index}`;
              if (kind === "Bookmarks" && message.role === "assistant") {
                return <Markdown key={index} id={id} text={message.text} className="rounded-lg bg-zinc-900 p-3 text-zinc-200" />;
              }
              return (
                <p id={id} key={index} className={cn("whitespace-pre-wrap rounded-lg p-2 text-sm [overflow-wrap:anywhere]",
                  message.role === "user" ? "ml-6 bg-sky-950 text-sky-100" : "mr-6 bg-zinc-900 text-zinc-200")}>
                  {message.text}
                </p>
              );
            })}
            {busy ? <p className="flex items-center gap-2 text-xs text-zinc-400"><LoaderCircle className="size-4 animate-spin" /> Thinking…</p> : null}
            {error ? <p role="alert" className="text-xs text-amber-300">{error}</p> : null}
          </div>
          <form className="flex gap-2 border-t border-zinc-800 p-2" onSubmit={(event) => { event.preventDefault(); void send(); }}>
            <textarea aria-label="Your question" rows={2} value={draft} onChange={(event) => setDraft(event.target.value)} onKeyDown={(event) => { if (event.key === "Enter" && !event.shiftKey) { event.preventDefault(); void send(); } }} placeholder={`Ask about ${kind.toLowerCase()}…`} className="min-w-0 flex-1 resize-none rounded-md border border-zinc-700 bg-zinc-900 px-2 py-1.5 text-sm outline-none focus:border-sky-500" />
            <Button id="send-question-button" type="submit" variant="primary" disabled={!draft.trim() || busy} aria-label="Send question"><Send className="size-4" /></Button>
          </form>
        </section>
      ) : null}
    </>
  );
}
