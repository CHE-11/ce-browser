import { useRef } from "react";
import { errorText, usePageToolRequests, useTabToolStatus } from "../use-page-tool";
import { IconButton } from "@/components/IconButton";
import { openPopup, uniqueDownloadPath, printTabToPdf, extractPage, printHtmlToPdf, openSavedFile } from "@/lib/browser-client";
import { cn } from "@/lib/cn";
import { TabInfo, BrowserSettings, ExtractedPage, PageToolRequest } from "@type/browser";
import { LoaderCircle, Check, Printer } from "lucide-react";
import { tabParams, capturable } from "../shared";
import { fileNameFromTemplate, storedFileNameTemplate, type FileNameSource } from "./file-name";
import { contentStateFrom, buildDocument, parsePage, renderOffscreen } from "./print-document";
import { DEFAULT_PRINT_SETTINGS, applyPrintPreset, pdfOptions, contentBox } from "./print-options";

type PrintPdfButtonProps = {
  activeTab: TabInfo | undefined;
  settings: BrowserSettings | null;
};

/** Tabs whose PDF is still saving. Another tab can start while these finish. */
const runningTabs = new Set<number>();

export function PrintPdfButton({ activeTab, settings }: PrintPdfButtonProps) {
  const buttonRef = useRef<HTMLButtonElement>(null);
  const [statusByTab, setStatus] = useTabToolStatus();
  const settingsRef = useRef(settings);
  settingsRef.current = settings;

  const showPopover = (params: URLSearchParams) => {
    const anchor = buttonRef.current;
    if (anchor) {
      void openPopup("print-pdf", anchor, { params: params.toString() });
    }
  };

  const open = () => {
    if (activeTab) {
      showPopover(new URLSearchParams(tabParams(activeTab)));
    }
  };

  const run = async (request: Extract<PageToolRequest, { tool: "print-pdf" }>) => {
    if (runningTabs.has(request.tabId)) {
      return;
    }
    runningTabs.add(request.tabId);
    const stored = settingsRef.current?.printEditor ?? DEFAULT_PRINT_SETTINGS;
    const preset =
      request.action === "quick" && request.presetId ? stored.presets.find((item) => item.id === request.presetId) : undefined;
    const format = preset ? applyPrintPreset(stored, preset.id) : stored;
    const result = new URLSearchParams({ tab: String(request.tabId), title: request.title, url: request.url });
    try {
      let page: ExtractedPage | null = null;
      if (preset) {
        setStatus(request.tabId, "busy");
        page = await extractPage(request.tabId);
      }
      const source: FileNameSource = {
        title: page?.title || request.title,
        url: page?.url || request.url,
        author: page?.byline ?? "",
        site: page?.siteName ?? "",
        published: page?.published ?? "",
        lang: page?.lang ?? "",
        preset: preset?.name ?? "",
      };
      const template = preset ? storedFileNameTemplate(preset) : "";
      const name = fileNameFromTemplate(template, source);
      setStatus(request.tabId, "busy");
      const path = await uniqueDownloadPath(name);
      if (request.action === "as-is") {
        await printTabToPdf(
          request.tabId,
          { ...pdfOptions(format, request.title, request.url), backgrounds: true },
          path,
        );
      } else {
        const read = page ?? (await extractPage(request.tabId));
        const state = contentStateFrom(format);
        const built = buildDocument(parsePage(read), read, state, format);
        const html = await renderOffscreen(built.html, state, contentBox(format).width);
        await printHtmlToPdf(
          html,
          pdfOptions(format, read.title || request.title, read.url || request.url),
          path,
          request.tabId,
        );
      }
      result.set("status", "saved");
      result.set("path", path);
      setStatus(request.tabId, "done");
      if (format.openAfterSave) {
        void openSavedFile(path).catch(() => undefined);
        return;
      }
    } catch (error) {
      result.set("status", "error");
      result.set("message", errorText(error));
      setStatus(request.tabId, "failed");
    } finally {
      runningTabs.delete(request.tabId);
    }
    showPopover(result);
  };

  usePageToolRequests("print-pdf", (request) => void run(request));

  const status = activeTab ? (statusByTab.get(activeTab.id) ?? "idle") : "idle";
  const busy = status === "busy";
  const label = busy
    ? "Saving PDF…"
    : status === "done"
      ? "PDF saved"
      : status === "failed"
        ? "Couldn't save PDF"
        : "Print to PDF";

  return (
    <IconButton
      id="address-print-pdf"
      ref={buttonRef}
      label={label}
      disabled={busy || !capturable(activeTab?.url)}
      className={cn(status === "done" && "text-sky-300", status === "failed" && "text-amber-300")}
      onClick={open}
    >
      {busy ? (
        <LoaderCircle id="address-print-pdf-icon" className="animate-spin" aria-hidden />
      ) : status === "done" ? (
        <Check id="address-print-pdf-icon" aria-hidden />
      ) : (
        <Printer id="address-print-pdf-icon" aria-hidden />
      )}
    </IconButton>
  );
}
