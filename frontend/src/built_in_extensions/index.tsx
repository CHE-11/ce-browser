import type { BrowserSettings, TabInfo } from "../../../types/browser";
import { AdBlockerButton } from "./ad-blocker/AdBlockerButton";
import { PageControlsButton } from "./page-controls/PageControlsButton";
import { ClearCacheButton } from "./clear-cache/ClearCacheButton";
import { ClearSiteDataButton } from "./clear-site-data/ClearSiteDataButton";
import { WaybackButton } from "./wayback/WaybackButton";
import { PageCaptureButton } from "./page-capture/PageCaptureButton";
import { WebpageMarkdownButton } from "./webpage-markdown/WebpageMarkdownButton";
import { PasswordButton } from "./password/Password";
import { MediaHubButton } from "./media/MediaHubButton";
import { PrintPdfButton } from "./print-to-pdf/PrintPdfButton";
import { ReadingButton } from "./reading/Reading";
import { RewriteButton } from "./rewrite/RewriteButton";
import { ShoppingButton } from "./shopping/ShoppingButton";
import { TranslateButton } from "./translate/Translate";
import { WhatRunsButton } from "./what-runs/WhatRunsButton";
import { AgentButton } from "./automation/AgentButton";
import { AutomationsButton } from "./automation/AutomationsButton";
import { ExtractButton } from "./automation/ExtractButton";
import { RecordFlowButton } from "./automation/RecordFlowButton";
import { BoardsButton } from "./boards/popover/BoardsButton";
import { DebugHudButton } from "./debug-hud/DebugHudButton";
import { FontPickerButton } from "./font-picker/FontPickerButton";
import { NetworkButton } from "./network/NetworkButton";
import { NetworkSpeedButton } from "./network-speed/NetworkSpeedButton";
import { RewritesButton } from "./rewrites/RewritesButton";
import { ConsoleButton } from "./console/ConsoleButton";
import { ScriptingButton } from "./scripting/ScriptingButton";
import { StylePickerButton } from "./style-picker/StylePickerButton";
import { LightDarkButton } from "./light-dark/LightDarkButton";
import { ThemePickerButton } from "./theme-picker/ThemePickerButton";

/** One pinned built-in tool. Unknown ids render nothing. */
export function ToolbarIcon({ id, activeTab, settings }: { id: string; activeTab: TabInfo | undefined; settings: BrowserSettings | null }) {
  switch (id) {
    case "print-pdf":
      return <PrintPdfButton activeTab={activeTab} settings={settings} />;
    case "page-capture":
      return <PageCaptureButton activeTab={activeTab} settings={settings} />;
    case "webpage-markdown":
      return <WebpageMarkdownButton activeTab={activeTab} settings={settings} />;
    case "boards":
      return <BoardsButton activeTab={activeTab} />;
    case "media-hub":
      return <MediaHubButton />;
    case "clear-cache":
      return <ClearCacheButton activeTab={activeTab} />;
    case "clear-site-data":
      return <ClearSiteDataButton activeTab={activeTab} />;
    case "wayback":
      return <WaybackButton activeTab={activeTab} />;
    case "what-runs":
      return <WhatRunsButton activeTab={activeTab} />;
    case "ad-blocker":
      return <AdBlockerButton activeTab={activeTab} settings={settings} />;
    case "page-controls":
      return <PageControlsButton activeTab={activeTab} />;
    case "network":
      return <NetworkButton activeTab={activeTab} />;
    case "network-speed":
      return <NetworkSpeedButton />;
    case "scripting":
      return <ScriptingButton />;
    case "console":
      return <ConsoleButton />;
    case "rewrites":
      return <RewritesButton />;
    case "theme-picker":
      return <ThemePickerButton />;
    case "light-dark":
      return <LightDarkButton />;
    case "font-picker":
      return <FontPickerButton />;
    case "style-picker":
      return <StylePickerButton />;
    case "translate":
      return <TranslateButton activeTab={activeTab} />;
    case "password":
      return <PasswordButton activeTab={activeTab} />;
    case "shopping":
      return <ShoppingButton activeTab={activeTab} />;
    case "rewrite":
      return <RewriteButton activeTab={activeTab} />;
    case "reading":
      return <ReadingButton activeTab={activeTab} />;
    case "agent":
      return <AgentButton />;
    case "automations":
      return <AutomationsButton />;
    case "record-flow":
      return <RecordFlowButton activeTab={activeTab} />;
    case "extract":
      return <ExtractButton activeTab={activeTab} />;
    case "debug-hud":
      return <DebugHudButton />;
    default:
      return null;
  }
}
