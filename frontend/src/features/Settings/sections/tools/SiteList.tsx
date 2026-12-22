import { useState } from "react";
import { X } from "lucide-react";
import { Button } from "@/components/Button";
import { IconButton } from "@/components/IconButton";
import { inputClass, useSettingVisible } from "../../SettingsControls";
export function SiteList({
  id,
  label,
  hint,
  empty,
  sites,
  included = [],
  includedNote,
  onChange,
}: {
  id: string;
  label: string;
  hint: string;
  empty: string;
  sites: string[];
  /** Sites kept on this list from somewhere else. They can't be removed here. */
  included?: string[];
  includedNote?: string;
  onChange: (sites: string[]) => void;
}) {
  const [draft, setDraft] = useState("");
  const visible = useSettingVisible(label, hint, empty, includedNote, ...sites, ...included);
  if (!visible) {
    return null;
  }
  const add = () => {
    const site = draft.trim();
    if (!site) {
      return;
    }
    if (!sites.includes(site)) {
      onChange([...sites, site]);
    }
    setDraft("");
  };
  return (
    <div id={id} className="px-5 py-3">
      <div id={`${id}-label`} className="text-sm text-zinc-100">
        {label}
      </div>
      <div id={`${id}-hint`} className="mb-2 text-xs text-zinc-500">
        {hint}
      </div>
      <div id={`${id}-add`} className="mb-2 flex gap-2">
        <input
          id={`${id}-input`}
          value={draft}
          placeholder="example.com"
          className={inputClass}
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault();
              add();
            }
          }}
        />
        <Button id={`${id}-add-button`} size="sm" disabled={!draft.trim()} onClick={add}>
          Add
        </Button>
      </div>
      {sites.length === 0 && included.length === 0 ? (
        <div id={`${id}-empty`} className="text-xs text-zinc-500">
          {empty}
        </div>
      ) : (
        <ul id={`${id}-list`} className="flex flex-col gap-1">
          {sites.map((site) => (
            <li id={`${id}-${site}`} key={site} className="flex h-8 items-center justify-between rounded-md bg-zinc-950 pl-3 pr-1 text-sm text-zinc-200">
              <span id={`${id}-${site}-host`} className="truncate">
                {site}
              </span>
              <IconButton id={`${id}-${site}-remove`} label={`Remove ${site}`} onClick={() => onChange(sites.filter((item) => item !== site))}>
                <X id={`${id}-${site}-remove-icon`} aria-hidden />
              </IconButton>
            </li>
          ))}
          {included.map((site) => (
            <li id={`${id}-included-${site}`} key={site} className="flex h-8 items-center justify-between gap-2 rounded-md bg-zinc-950 pl-3 pr-3 text-sm text-zinc-200">
              <span id={`${id}-included-${site}-host`} className="truncate">
                {site}
              </span>
              {includedNote ? (
                <span id={`${id}-included-${site}-note`} className="shrink-0 text-xs text-zinc-500">
                  {includedNote}
                </span>
              ) : null}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
