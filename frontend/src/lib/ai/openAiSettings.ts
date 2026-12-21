import type { TabInfo } from "@type/browser";
import { activateTab, createTab, navigate } from "@/lib/browser-client";
const AI_SETTINGS_URL = "ce://settings?focus=settings-ai";
export function openAiSettings(tabs: TabInfo[]) {
  const open = tabs.find((tab) => tab.url.startsWith("ce://settings"));
  if (!open) {
    void createTab(AI_SETTINGS_URL);
    return;
  }
  void activateTab(open.id).then(() => navigate(open.id, AI_SETTINGS_URL));
}
