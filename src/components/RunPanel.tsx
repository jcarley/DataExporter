import { Button } from "flowbite-react";
import { useState } from "react";
import { CircleAlert, CircleCheck, CircleDashed, Loader } from "lucide-react";
import { useExporterStore } from "../stores/exporterStore";
import { errorText } from "../lib/ipc";
import { revealLog, type Step } from "../lib/exporterClient";

const STEPS: { step: Step; label: string }[] = [
  { step: "extract", label: "Extract schema" },
  { step: "drop", label: "Prepare database" },
  { step: "schema", label: "Create objects" },
  { step: "data", label: "Copy data" },
  { step: "sequences", label: "Update sequences" },
];
const LABELS: Record<string, string> = { ...Object.fromEntries(STEPS.map((s) => [s.step, s.label])), cleanup: "Clean up" };
const n = (v: number) => v.toLocaleString("en-US");

export default function RunPanel() {
  const { status, step: current, schema, data, copying, summary, error, log } = useExporterStore((s) => s.run);
  const [revealFailed, setRevealFailed] = useState(false);
  if (status === "idle") return null;

  const reveal = async (path: string) => {
    setRevealFailed(false);
    try {
      await revealLog(path);
    } catch {
      setRevealFailed(true);
    }
  };

  const tables = copying?.filter((t) => t !== null) ?? [];

  // Cleanup follows the last shown step, so every shown step counts as done.
  const currentIdx = current === "cleanup" ? STEPS.length : STEPS.findIndex((s) => s.step === current);

  return (
    <section aria-label="Refresh progress" className="rounded-xl border border-border bg-paper p-4">
      <ol className="space-y-2 text-sm">
        {STEPS.map(({ step, label }, i) => {
          const state =
            status === "done" || i < currentIdx
              ? "Done"
              : i === currentIdx
                ? status === "failed"
                  ? "Failed"
                  : "In progress"
                : "Waiting";
          const Icon = { Done: CircleCheck, Failed: CircleAlert, "In progress": Loader, Waiting: CircleDashed }[state];
          const progress =
            step === "schema" && schema
              ? `${n(schema.done)} / ${n(schema.total)}`
              : step === "data" && data
                ? `${n(data.done)} / ${n(data.total)} tables`
                : null;
          return (
            <li key={step} className="flex items-center gap-2 text-ink">
              <Icon aria-hidden="true" className={`size-4 shrink-0 ${state === "Done" ? "text-success" : state === "Failed" ? "text-danger" : "text-muted"}`} />
              <span className="flex-1">
                {progress ? `${label} ` : label}
                {progress && <span className="font-mono text-muted">{progress}</span>}
              </span>
              <span className="text-muted">{state}</span>
            </li>
          );
        })}
      </ol>
      {log !== undefined && (
        <div className="mt-3 flex items-center gap-3 text-sm text-muted">
          {log === null ? (
            "Log unavailable for this run."
          ) : (
            <>
              <span className="font-mono text-ink">{log.split(/[\\/]/).pop()}</span>
              <Button color="alternative" size="xs" onClick={() => void reveal(log)}>
                Show log file
              </Button>
              {revealFailed && <span className="text-danger">Couldn't open the log folder.</span>}
            </>
          )}
        </div>
      )}
      {status === "running" && current === "data" && data && tables.length > 0 && (
        <div className="mt-4 border-t border-border pt-3">
          <p className="flex justify-between gap-4 text-xs text-muted">
            <span>Copying now</span>
            <span className="font-mono">
              {n(tables.reduce((sum, t) => sum + t.rows, data.rows))} / {n(data.rowCount)} rows in total
            </span>
          </p>
          <ul aria-label="Copying now" className="mt-2 space-y-2 font-mono text-code">
            {tables.map((t) => (
              <li key={t.name} className="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)_16rem] items-center gap-4">
                <span className="flex min-w-0 items-baseline gap-2 text-ink">
                  <span className="truncate" title={t.name}>{t.name}</span>
                  {t.rowByRow && <span className="shrink-0 font-sans text-xs text-muted">row by row</span>}
                </span>
                <progress
                  aria-label={t.name}
                  value={t.rows}
                  max={Math.max(t.rowCount, 1)}
                  className="h-1.5 w-full appearance-none overflow-hidden rounded-full bg-wash [&::-webkit-progress-bar]:bg-wash [&::-webkit-progress-value]:bg-primary"
                />
                <span className="text-right text-muted">
                  {n(t.rows)} / {n(t.rowCount)} rows
                </span>
              </li>
            ))}
          </ul>
        </div>
      )}
      {status === "done" && summary && (
        <div role="status" className="mt-4 space-y-3 border-t border-border pt-4 text-sm">
          <p className="flex items-center gap-1.5 font-semibold text-success">
            <CircleCheck aria-hidden="true" className="size-4 shrink-0" />
            Refresh complete
          </p>
          <p className="text-ink">{`${summary.tablesCopied} tables, ${summary.rowsCopied} rows copied`}</p>
          {summary.skipped.length > 0 && (
            <div className="rounded-lg bg-warning-soft p-3 text-warning">
              <p className="flex items-center gap-1.5 font-semibold">
                <CircleAlert aria-hidden="true" className="size-4 shrink-0" />
                {`${summary.skipped.length} objects couldn't be created and were skipped`}
              </p>
              <ul className="mt-2 space-y-1">
                {summary.skipped.map((o, i) => (
                  // Index key: the same object name can be listed more than once.
                  <li key={i}>
                    <span className="font-mono">{o.object}</span> <span className="block">{o.error}</span>
                  </li>
                ))}
              </ul>
            </div>
          )}
          {summary.tablesSkipped.length > 0 && (
            <div className="rounded-lg bg-warning-soft p-3 text-warning">
              <p className="flex items-center gap-1.5 font-semibold">
                <CircleAlert aria-hidden="true" className="size-4 shrink-0" />
                Data not copied because the table couldn't be created
              </p>
              <ul className="mt-2 space-y-1 font-mono">
                {summary.tablesSkipped.map((t) => (
                  <li key={t}>{t}</li>
                ))}
              </ul>
            </div>
          )}
          {summary.tablesRowByRow.length > 0 && (
            <div className="rounded-lg bg-warning-soft p-3 text-warning">
              <p className="flex items-center gap-1.5 font-semibold">
                <CircleAlert aria-hidden="true" className="size-4 shrink-0" />
                Copied row by row (large values)
              </p>
              <ul className="mt-2 space-y-1 font-mono">
                {summary.tablesRowByRow.map((t) => (
                  <li key={t}>{t}</li>
                ))}
              </ul>
            </div>
          )}
        </div>
      )}
      {status === "failed" && error && (
        <div role="alert" className="mt-4 space-y-2 border-t border-border pt-4 text-sm">
          <p className="flex items-center gap-1.5 font-semibold text-danger">
            <CircleAlert aria-hidden="true" className="size-4 shrink-0" />
            {error.kind === "refresh_failed"
              ? `Refresh failed during ${LABELS[error.step] ?? error.step}`
              : "Refresh failed"}
          </p>
          {error.kind === "refresh_failed" && error.table && <p className="font-mono text-ink">{error.table}</p>}
          <p className="text-ink">{errorText(error)}</p>
          {error.kind === "refresh_failed" && error.output && (
            <details>
              <summary className="cursor-pointer text-primary">Show output</summary>
              <pre className="mt-2 overflow-auto rounded-lg bg-fog p-3 font-mono text-code text-ink">{error.output}</pre>
            </details>
          )}
        </div>
      )}
    </section>
  );
}
