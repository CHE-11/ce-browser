import { useEffect, useState } from "react";
import { DatasetsView } from "@/built_in_extensions/extract/DatasetsView";
import { useAppearanceFromSettings, useDatasets, useTabs } from "@/lib/use-browser";

export function DatasetsPage({ params }: { params: URLSearchParams }) {
  useAppearanceFromSettings();
  const { snapshot, loaded, error } = useDatasets();
  const { windowTabs } = useTabs();
  const initial = params.get("dataset");
  const [selected, select] = useState<string | null>(initial);
  useEffect(() => {
    document.title = "Datasets";
    select(initial);
  }, [initial]);
  const pages = windowTabs.filter((tab) => /^https?:/.test(tab.url));
  return (
    <main id="datasets-page" className="flex h-screen flex-col bg-zinc-950 text-zinc-100">
      <h1 id="datasets-title" className="border-b border-zinc-800 px-6 py-4 text-lg font-semibold">Datasets</h1>
      {error && <p id="datasets-error" role="alert" className="p-6 text-red-300">{error}</p>}
      {loaded && !error && <DatasetsView datasets={snapshot ?? []} selectedId={selected} pickTabs={pages} onSelect={select} />}
    </main>
  );
}
