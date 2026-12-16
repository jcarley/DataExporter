import { Button, Checkbox, TextInput } from "flowbite-react";
import { CircleAlert, Search } from "lucide-react";
import { useState } from "react";
import { errorText } from "../lib/ipc";
import { useExporterStore } from "../stores/exporterStore";

export default function TableList() {
  const loaded = useExporterStore((s) => s.tablesFor === s.source);
  const all = useExporterStore((s) => s.tables);
  const error = useExporterStore((s) => s.tablesError);
  const unticked = useExporterStore((s) => s.unticked);
  const toggle = useExporterStore((s) => s.toggle);
  const setAll = useExporterStore((s) => s.setAll);
  const [query, setQuery] = useState("");

  const tables = loaded ? all : [];
  const q = query.trim().toLowerCase();
  const rows = tables
    .map((t) => ({ ...t, key: `${t.schema}.${t.name}` }))
    .filter((t) => t.key.toLowerCase().includes(q));
  const selected = tables.length - unticked.size;

  return (
    <section aria-label="Tables" className="rounded-xl border border-border bg-paper">
      <div className="flex items-center gap-2 border-b border-border p-3">
        <TextInput
          type="search"
          aria-label="Search tables"
          placeholder="Search tables"
          icon={() => <Search aria-hidden="true" className="size-4 text-muted" />}
          className="flex-1"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <Button color="alternative" disabled={!loaded} onClick={() => setAll(true)}>
          Select all
        </Button>
        <Button color="alternative" disabled={!loaded} onClick={() => setAll(false)}>
          Select none
        </Button>
      </div>
      <p className="border-b border-border px-3 py-2 text-sm text-muted">
        Every table's structure is copied. Untick a table to leave its data behind, such as large audit or log tables.
      </p>
      {error && (
        <p role="alert" className="flex items-center gap-1.5 border-b border-border px-3 py-2 text-sm text-danger">
          <CircleAlert aria-hidden="true" className="size-4 shrink-0" />
          {`Couldn't load tables: ${errorText(error)}`}
        </p>
      )}
      {!loaded && !error && (
        <p className="border-b border-border px-3 py-2 text-sm text-muted">Test the source connection to load its tables.</p>
      )}
      <table className="w-full text-sm">
        <thead>
          <tr className="border-b border-border text-left text-xs font-medium text-muted">
            <th scope="col" className="w-24 px-3 py-2 font-medium">Copy data</th>
            <th scope="col" className="px-3 py-2 font-medium">Table</th>
            <th scope="col" className="px-3 py-2 text-right font-medium">Rows</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((t) => (
            <tr key={t.key} className="border-b border-border last:border-b-0">
              <td className="px-3 py-2">
                <Checkbox aria-label={t.key} checked={!unticked.has(t.key)} onChange={() => toggle(t.key)} />
              </td>
              <td className="px-3 py-2 font-mono text-[13px] text-ink">{t.key}</td>
              <td className="px-3 py-2 text-right font-mono text-[13px] text-ink">{t.rowCount.toLocaleString()}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <p className="border-t border-border px-3 py-2 text-xs text-muted">
        Copying data for {selected} of {tables.length} tables
      </p>
    </section>
  );
}
