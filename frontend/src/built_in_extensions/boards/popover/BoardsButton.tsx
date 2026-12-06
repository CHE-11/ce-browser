import { useEffect, useRef, useState, type DragEvent as ReactDragEvent } from "react";
import { Check, LayoutGrid, LoaderCircle } from "lucide-react";
import { IconButton } from "@/components/IconButton";
import { closePopup, currentWindowLabel, listBoards, onBoardDropSignal, openPopup, pinElement, pinLink, pinPage, pinRegion, showNotice } from "@/lib/browser-client";
import { cn } from "@/lib/cn";
import type { PageToolRequest, Pin, TabInfo } from "@type/browser";
import { errorText, usePageToolRequests, useToolStatus } from "../../use-page-tool";
import { tabParams } from "../../shared";
import { isBoardFileDrag, isEmptyDrop, readBoardDrop, saveBoardDrop, savedDropMessage, type BoardDropPayload } from "../drop-save";
import { folderTargetName } from "../FolderPicker";
import { UNCATEGORIZED } from "../folder-tree";

type BoardsRequest = Extract<PageToolRequest, { tool: "boards" }>;

type HeldDrop = { ticket: number; drop: BoardDropPayload };

/** How long the drop popover stays open after the pointer leaves, so it can be reached. */
const DROP_CLOSE_MS = 600;

export function BoardsButton({ activeTab }: { activeTab: TabInfo | undefined }) {
  const buttonRef = useRef<HTMLButtonElement>(null);
  const [status, setStatus] = useToolStatus();
  const [armed, setArmed] = useState(false);
  const dropOpen = useRef(false);
  const overButton = useRef(false);
  const overPopup = useRef(false);
  const closeTimer = useRef<number | null>(null);
  const generation = useRef(0);
  const ignoreClick = useRef(false);
  const tabRef = useRef(activeTab);
  tabRef.current = activeTab;
  const scheduleCloseRef = useRef<() => void>(() => undefined);
  const lastOver = useRef(0);
  const held = useRef(new Map<number, HeldDrop>());
  const placing = useRef(false);
  const placeTicket = useRef(0);

  const cancelClose = () => {
    if (closeTimer.current !== null) {
      window.clearTimeout(closeTimer.current);
      closeTimer.current = null;
    }
  };

  const scheduleClose = () => {
    if (placing.current) {
      return;
    }
    cancelClose();
    const ticket = generation.current;
    closeTimer.current = window.setTimeout(() => {
      closeTimer.current = null;
      if (ticket !== generation.current || overButton.current || overPopup.current || !dropOpen.current) {
        return;
      }
      dropOpen.current = false;
      setArmed(false);
      void closePopup();
    }, DROP_CLOSE_MS);
  };
  scheduleCloseRef.current = scheduleClose;

  useEffect(() => {
    const signals = onBoardDropSignal((signal) => {
      if (signal.window !== currentWindowLabel()) {
        return;
      }
      if (signal.state === "done") {
        if (typeof signal.hold === "number") {
          const pending = held.current.get(signal.hold);
          held.current.delete(signal.hold);
          const folderId = signal.folderId;
          const tab = tabRef.current;
          if (pending && typeof folderId === "string" && tab) {
            setStatus("busy");
            void saveBoardDrop(pending.drop, folderId, tab.id)
              .then(async (saved) => {
                const snapshot = await listBoards().catch(() => null);
                const name = snapshot ? folderTargetName(snapshot, folderId) : "a folder";
                setStatus("done");
                await showNotice(savedDropMessage(saved, name)).catch(() => undefined);
              })
              .catch((error: unknown) => {
                setStatus("failed");
                void showNotice(errorText(error)).catch(() => undefined);
              });
          }
        }
        if (held.current.size === 0) {
          placing.current = false;
          overPopup.current = false;
          dropOpen.current = false;
          if (closeTimer.current !== null) {
            window.clearTimeout(closeTimer.current);
            closeTimer.current = null;
          }
          if (!overButton.current) {
            setArmed(false);
          }
        }
        return;
      }
      overPopup.current = signal.state === "over";
      if (signal.state === "over") {
        if (closeTimer.current !== null) {
          window.clearTimeout(closeTimer.current);
          closeTimer.current = null;
        }
        return;
      }
      if (!overButton.current) {
        scheduleCloseRef.current();
      }
    });
    // A drag that leaves this webview for the popover does not always emit dragleave.
    const watch = window.setInterval(() => {
      if (!overButton.current || Date.now() - lastOver.current < 200) {
        return;
      }
      overButton.current = false;
      setArmed(false);
      scheduleCloseRef.current();
    }, 100);
    return () => {
      window.clearInterval(watch);
      cancelClose();
      void signals.then((stop) => stop());
    };
  }, []);

  const showPopover = (kind: "boards" | "board-images", params: URLSearchParams) => {
    const anchor = buttonRef.current;
    if (anchor) {
      void openPopup(kind, anchor, { params: params.toString() });
    }
  };

  const openDrop = () => {
    const tab = tabRef.current;
    const anchor = buttonRef.current;
    if (!tab || !anchor || dropOpen.current) {
      return;
    }
    dropOpen.current = true;
    generation.current += 1;
    void openPopup("board-drop", anchor, { params: tabParams(tab), focus: false }).then(
      (opened) => {
        if (!opened) {
          dropOpen.current = false;
        }
      },
      () => {
        dropOpen.current = false;
      },
    );
  };

  const open = () => {
    if (ignoreClick.current) {
      ignoreClick.current = false;
      return;
    }
    generation.current += 1;
    cancelClose();
    dropOpen.current = false;
    overPopup.current = false;
    setArmed(false);
    if (activeTab) {
      showPopover("boards", new URLSearchParams(tabParams(activeTab)));
    }
  };

  const allowDrop = (event: ReactDragEvent<HTMLButtonElement>) => {
    if (!isBoardFileDrag(event.dataTransfer)) {
      return;
    }
    event.preventDefault();
    event.dataTransfer.dropEffect = "copy";
    lastOver.current = Date.now();
    overButton.current = true;
    setArmed(true);
    cancelClose();
    openDrop();
  };

  const leaveDrop = (event: ReactDragEvent<HTMLButtonElement>) => {
    const next = event.relatedTarget;
    if (next instanceof Node && event.currentTarget.contains(next)) {
      return;
    }
    overButton.current = false;
    lastOver.current = 0;
    setArmed(false);
    scheduleClose();
  };

  const dropOnButton = (event: ReactDragEvent<HTMLButtonElement>) => {
    const tab = tabRef.current;
    const anchor = buttonRef.current;
    if (!tab || !anchor || !isBoardFileDrag(event.dataTransfer)) {
      return;
    }
    event.preventDefault();
    const drop = readBoardDrop(event.dataTransfer, tab.url);
    ignoreClick.current = true;
    generation.current += 1;
    cancelClose();
    overButton.current = false;
    setArmed(false);
    if (isEmptyDrop(drop)) {
      placing.current = false;
      dropOpen.current = false;
      void closePopup();
      void showNotice("Drop an image, file, folder or link.").catch(() => undefined);
      return;
    }
    // The file stays in this webview. The popup only picks a folder, then the done signal saves it.
    const ticket = ++placeTicket.current;
    held.current.set(ticket, { ticket, drop });
    placing.current = true;
    dropOpen.current = true;
    overPopup.current = true;
    const params = `${tabParams(tab)}&place=1&hold=${ticket}`;
    void openPopup("board-drop", anchor, { params, focus: false }).then(
      (opened) => {
        if (opened || !held.current.has(ticket)) {
          return;
        }
        held.current.delete(ticket);
        if (held.current.size === 0) {
          placing.current = false;
          dropOpen.current = false;
          overPopup.current = false;
        }
      },
      () => {
        held.current.delete(ticket);
        if (held.current.size === 0) {
          placing.current = false;
          dropOpen.current = false;
          overPopup.current = false;
        }
        void showNotice("Couldn't open the folder picker.").catch(() => undefined);
      },
    );
  };

  const capture = (request: BoardsRequest): Promise<Pin> => {
    switch (request.action) {
      case "full-page":
        return pinPage(request.tabId, request.folderId, true);
      case "region":
        return pinRegion(request.tabId, request.folderId);
      case "element":
        return pinElement(request.tabId, request.folderId);
      case "link":
        return pinLink(request.tabId, request.folderId);
      default:
        return pinPage(request.tabId, request.folderId, false);
    }
  };

  const run = async (request: BoardsRequest) => {
    const result = new URLSearchParams({ tab: String(request.tabId), title: request.title, url: request.url });
    if (request.action === "images") {
      result.set("folder", request.folderId);
      showPopover("board-images", result);
      return;
    }
    setStatus("busy");
    try {
      const pin = await capture(request);
      result.set("status", "saved");
      result.set("pin", pin.id);
      result.set("folder", pin.folderIds[0] ?? UNCATEGORIZED);
      setStatus("done");
    } catch (error) {
      const message = errorText(error);
      if (/cancelled/i.test(message)) {
        setStatus("idle");
        return;
      }
      result.set("status", "error");
      result.set("message", message);
      setStatus("failed");
    }
    showPopover("boards", result);
  };

  usePageToolRequests("boards", (request) => void run(request));

  const label = armed
    ? "Drop to choose a folder"
    : status === "busy"
      ? "Saving to board…"
      : status === "done"
        ? "Saved to board"
        : status === "failed"
          ? "Couldn't save to board"
          : "Boards";

  return (
    <IconButton
      id="address-boards"
      ref={buttonRef}
      label={label}
      disabled={status === "busy" || !activeTab}
      className={cn(status === "done" && "text-sky-300", status === "failed" && "text-amber-300", armed && "bg-sky-500/20 text-sky-100 ring-2 ring-sky-400")}
      onClick={open}
      onDragEnter={allowDrop}
      onDragOver={allowDrop}
      onDragLeave={leaveDrop}
      onDrop={dropOnButton}
    >
      {status === "busy" ? (
        <LoaderCircle id="address-boards-icon" className="animate-spin" aria-hidden />
      ) : status === "done" ? (
        <Check id="address-boards-icon" aria-hidden />
      ) : (
        <LayoutGrid id="address-boards-icon" aria-hidden />
      )}
    </IconButton>
  );
}
