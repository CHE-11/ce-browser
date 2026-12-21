import { useEffect, useState } from "react";
import { X } from "lucide-react";
import type { AutomationSettings } from "@type/browser";
import { Button } from "@/components/Button";
import { IconButton } from "@/components/IconButton";
import { Toggle } from "@/components/Toggle";
import {
  automationSecretNames,
  clearAutomationSecret,
  openAutomations,
  setAutomationSecret,
} from "@/lib/browser-client";
import { SETTINGS_SECTIONS } from "../../settings-sections";
import { errorText, inputClass, matchesQuery, Row, Section, useReportMatch, useSettingVisible, type SettingsSectionProps } from "../../SettingsControls";

const section = SETTINGS_SECTIONS.find((item) => item.id === "settings-automation")!;

const TEXT = {
  enabled: "Allow browser automation",
  enabledHint: "Recorded flows and schedules. Off stops new runs.",
  confirm: "Ask before sensitive actions",
  confirmHint: "Purchases, payments, sends, deletes, and posts wait for your approval. Uploads always ask.",
  screenshots: "Send screenshots to the model",
  screenshotsHint: "Off sends only the page text, which is cheaper but less reliable.",
  allowed: "Allowed sites",
  allowedHint: "When this list has sites, opening any other site asks first.",
  blocked: "Blocked sites",
  blockedHint: "Automation never acts on these sites or their subdomains. Sites blocked for AI are included.",
  secrets: "Saved secrets",
  secretsHint: "Flows type these as {{secret:name}} without seeing them. Encrypted with Windows DPAPI and never synced.",
  scheduler: "Run scheduled flows",
  schedulerHint: "Flows with triggers run on their own while the browser is open.",
  battery: "Wait while on battery",
  batteryHint: "Scheduled runs wait until the PC is plugged in.",
  flows: "Flows and datasets",
  flowsHint: "Record, edit, and schedule flows. Export extracted data.",
};

export function AutomationSection({ settings, query, onUpdate, onError, onMatch }: SettingsSectionProps) {
  const automation = settings.automation;
  const aiBlockedSites = settings.aiBlockedSites ?? [];
  const visible = matchesQuery(
    query,
    section.title,
    "agent ai rpa",
    ...Object.values(TEXT),
    ...automation.allowedSites,
    ...automation.blockedSites,
    ...aiBlockedSites,
  );
  useReportMatch(section.id, visible, onMatch);
  const update = (patch: Partial<AutomationSettings>) => onUpdate({ automation: { ...automation, ...patch } });

  if (!visible) {
    return null;
  }

  return (
    <Section id={section.id} title={section.title}>
      <Row id="settings-automation-enabled" setting="automation.enabled" label={TEXT.enabled} hint={TEXT.enabledHint}>
        <Toggle id="settings-automation-enabled-toggle" checked={automation.enabled} onChange={(enabled) => update({ enabled })} />
      </Row>
      <Row id="settings-automation-confirm" setting="automation.confirmSensitive" label={TEXT.confirm} hint={TEXT.confirmHint}>
        <Toggle id="settings-automation-confirm-toggle" checked={automation.confirmSensitive} onChange={(confirmSensitive) => update({ confirmSensitive })} />
      </Row>
      <SiteList
        id="settings-automation-allowed"
        label={TEXT.allowed}
        hint={TEXT.allowedHint}
        empty="Every site is allowed."
        sites={automation.allowedSites}
        onChange={(allowedSites) => update({ allowedSites })}
      />
      <SiteList
        id="settings-automation-blocked"
        label={TEXT.blocked}
        hint={TEXT.blockedHint}
        empty="No blocked sites."
        sites={automation.blockedSites}
        included={aiBlockedSites.filter((site) => !automation.blockedSites.includes(site))}
        includedNote="Blocked for AI"
        onChange={(blockedSites) => update({ blockedSites })}
      />
      <Secrets onError={onError} />
      <Row id="settings-automation-scheduler" setting="automation.schedulerEnabled" label={TEXT.scheduler} hint={TEXT.schedulerHint}>
        <Toggle id="settings-automation-scheduler-toggle" checked={automation.schedulerEnabled} onChange={(schedulerEnabled) => update({ schedulerEnabled })} />
      </Row>
      <Row id="settings-automation-battery" setting="automation.pauseOnBattery" label={TEXT.battery} hint={TEXT.batteryHint}>
        <Toggle id="settings-automation-battery-toggle" checked={automation.pauseOnBattery} onChange={(pauseOnBattery) => update({ pauseOnBattery })} />
      </Row>
      <Row id="settings-automation-flows" label={TEXT.flows} hint={TEXT.flowsHint}>
        <Button id="settings-automation-flows-open" size="sm" variant="outline" onClick={() => void openAutomations().catch((reason: unknown) => onError(errorText(reason)))}>
          Open automations
        </Button>
      </Row>
    </Section>
  );
}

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

function Secrets({ onError }: { onError: SettingsSectionProps["onError"] }) {
  const [names, setNames] = useState<string[]>([]);
  const [name, setName] = useState("");
  const [value, setValue] = useState("");
  const visible = useSettingVisible(TEXT.secrets, TEXT.secretsHint, "password vault", ...names);

  useEffect(() => {
    void automationSecretNames()
      .then(setNames)
      .catch(() => setNames([]));
  }, []);

  if (!visible) {
    return null;
  }

  const save = () => {
    void setAutomationSecret(name.trim(), value)
      .then((next) => {
        setNames(next);
        setName("");
        setValue("");
        onError(null);
      })
      .catch((reason: unknown) => onError(errorText(reason)));
  };

  return (
    <div id="settings-automation-secrets" className="px-5 py-3">
      <div id="settings-automation-secrets-label" className="text-sm text-zinc-100">
        {TEXT.secrets}
      </div>
      <div id="settings-automation-secrets-hint" className="mb-2 text-xs text-zinc-500">
        {TEXT.secretsHint}
      </div>
      <div id="settings-automation-secrets-add" className="mb-2 flex gap-2">
        <input
          id="settings-automation-secrets-name"
          className={inputClass}
          value={name}
          placeholder="name, like shop.password"
          spellCheck={false}
          onChange={(event) => setName(event.target.value.toLowerCase())}
        />
        <input
          id="settings-automation-secrets-value"
          className={inputClass}
          type="password"
          autoComplete="off"
          value={value}
          placeholder="value"
          onChange={(event) => setValue(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && name.trim() && value) {
              event.preventDefault();
              save();
            }
          }}
        />
        <Button id="settings-automation-secrets-save" size="sm" disabled={!name.trim() || !value} onClick={save}>
          Save
        </Button>
      </div>
      {names.length === 0 ? (
        <div id="settings-automation-secrets-empty" className="text-xs text-zinc-500">
          No saved secrets.
        </div>
      ) : (
        <ul id="settings-automation-secrets-list" className="flex flex-col gap-1">
          {names.map((item) => (
            <li id={`settings-automation-secret-${item}`} key={item} className="flex h-8 items-center justify-between rounded-md bg-zinc-950 pl-3 pr-1 text-sm text-zinc-200">
              <code id={`settings-automation-secret-${item}-name`} className="truncate text-xs">
                {`{{secret:${item}}}`}
              </code>
              <IconButton
                id={`settings-automation-secret-${item}-remove`}
                label={`Delete secret ${item}`}
                onClick={() => void clearAutomationSecret(item).then(setNames).catch((reason: unknown) => onError(errorText(reason)))}
              >
                <X id={`settings-automation-secret-${item}-remove-icon`} aria-hidden />
              </IconButton>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

