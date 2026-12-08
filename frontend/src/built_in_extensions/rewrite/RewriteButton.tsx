import { PenLine } from "lucide-react";
import type { TabInfo } from "@type/browser";
import { ToolButton } from "../ToolButton";

export function RewriteButton({ activeTab }: { activeTab: TabInfo | undefined }) {
  return (
    <ToolButton
      id="rewrite"
      label="Rewrite copied text"
      kind="rewrite"
      icon={<PenLine id="address-rewrite-icon" aria-hidden />}
      activeTab={activeTab}
      needsPage={false}
    />
  );
}
