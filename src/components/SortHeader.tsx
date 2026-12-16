import { ArrowDown, ArrowUp } from "lucide-react";

export interface Sort<K extends string> {
  by: K;
  descending: boolean;
}

/** A column heading that sorts: names start A to Z, numbers start largest first. */
export default function SortHeader<K extends string>({ by, label, sort, onSort, className = "" }: {
  by: K | "name";
  label: string;
  sort: Sort<K | "name">;
  onSort: (sort: Sort<K | "name">) => void;
  className?: string;
}) {
  const active = sort.by === by;
  const Arrow = sort.descending ? ArrowDown : ArrowUp;
  return (
    <th
      scope="col"
      aria-sort={active ? (sort.descending ? "descending" : "ascending") : undefined}
      className={`px-3 py-2 font-medium ${className}`}
    >
      <button
        type="button"
        className="inline-flex cursor-pointer items-center gap-1 rounded-lg hover:text-ink focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
        onClick={() => onSort({ by, descending: active ? !sort.descending : by !== "name" })}
      >
        {label}
        <Arrow aria-hidden="true" className={`size-3.5 ${active ? "" : "invisible"}`} />
      </button>
    </th>
  );
}
