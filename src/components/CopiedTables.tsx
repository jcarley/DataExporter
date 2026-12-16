import { useState } from "react";
import type { RunSummary } from "../lib/exporterClient";
import { formatBytes, formatDuration } from "../lib/format";
import SortHeader, { type Sort } from "./SortHeader";

type Column = "name" | "rows" | "bytes" | "millis";

const NUMBER = "text-right [&>button]:flex-row-reverse";

/** What each table of the finished run took, slowest first. */
export default function CopiedTables({ summary }: { summary: RunSummary }) {
  const [sort, setSort] = useState<Sort<Column>>({ by: "millis", descending: true });
  const tables = [...summary.tables].sort((a, b) => {
    const byName = a.table.localeCompare(b.table);
    const order = sort.by === "name" ? byName : a[sort.by] - b[sort.by];
    return (sort.descending ? -order : order) || byName;
  });

  return (
    <section aria-label="Copied tables" className="mt-4 rounded-xl border border-border">
      <table className="w-full text-sm">
        <thead>
          <tr className="border-b border-border text-left text-xs font-medium text-muted">
            <SortHeader by="name" label="Table" sort={sort} onSort={setSort} />
            <SortHeader by="rows" label="Rows" sort={sort} onSort={setSort} className={NUMBER} />
            <SortHeader by="bytes" label="Size" sort={sort} onSort={setSort} className={NUMBER} />
            <SortHeader by="millis" label="Time" sort={sort} onSort={setSort} className={NUMBER} />
          </tr>
        </thead>
        <tbody className="font-mono text-code text-ink">
          {tables.map((t) => (
            <tr key={t.table} className="border-b border-border last:border-b-0">
              <td className="px-3 py-2">
                {t.table}
                {summary.tablesRowByRow.includes(t.table) && <span className="ml-2 font-sans text-xs text-muted">row by row</span>}
              </td>
              <td className="px-3 py-2 text-right">{t.rows.toLocaleString("en-US")}</td>
              <td className="px-3 py-2 text-right">{formatBytes(t.bytes)}</td>
              <td className="px-3 py-2 text-right">{formatDuration(t.millis)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}
