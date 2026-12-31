import { Button, Checkbox, Label, Modal, ModalBody, ModalHeader } from "flowbite-react";
import { CircleAlert, CircleCheck, CircleDashed } from "lucide-react";
import { useEffect, useState } from "react";
import PageHeader from "../components/PageHeader";
import { copyText, deleteLog, listLogs, openLogsFolder, readLog } from "../lib/exporterClient";
import type { LogEntry, LogOutcome } from "../lib/exporterClient";
import { errorText } from "../lib/ipc";
import { useExporterStore } from "../stores/exporterStore";

const OUTCOME: Record<LogOutcome, { label: string; Icon: typeof CircleCheck; tone: string }> = {
  succeeded: { label: "Succeeded", Icon: CircleCheck, tone: "text-success" },
  failed: { label: "Failed", Icon: CircleAlert, tone: "text-danger" },
  unfinished: { label: "Unfinished", Icon: CircleDashed, tone: "text-muted" },
};

const DATE = new Intl.DateTimeFormat("en-GB", {
  day: "numeric",
  month: "short",
  year: "numeric",
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
  hour12: false,
});

/** `refresh-2026-12-14-154210(-N).log` → "14 Dec 2026, 15:42:10"; the name itself if it doesn't match. */
export function logDate(name: string): string {
  const m = /^refresh-(\d{4})-(\d{2})-(\d{2})-(\d{2})(\d{2})(\d{2})/.exec(name);
  if (!m) return name;
  const [y, mo, d, h, mi, s] = m.slice(1).map(Number);
  return DATE.format(new Date(y, mo - 1, d, h, mi, s));
}

export default function LogsPage() {
  const [logs, setLogs] = useState<LogEntry[] | null>(null);
  const [listError, setListError] = useState<string | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [text, setText] = useState<string | null>(null);
  const [readError, setReadError] = useState<string | null>(null);
  const [folderError, setFolderError] = useState<string | null>(null);
  const [copy, setCopy] = useState<"idle" | "copied" | "failed">("idle");
  const [ticked, setTicked] = useState<ReadonlySet<string>>(new Set());
  const [confirming, setConfirming] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [deleteError, setDeleteError] = useState<string | null>(null);
  // The running refresh is still writing its log.
  const writing = useExporterStore((s) => (s.run.status === "running" ? s.run.log?.split(/[\\/]/).pop() : undefined));
  const deletable = logs?.filter((l) => l.name !== writing) ?? [];
  const count = (n: number) => (n === 1 ? "1 log" : `${n} logs`);

  useEffect(() => {
    listLogs()
      .then((l) => {
        setLogs(l);
        setSelected(l[0]?.name ?? null);
      })
      .catch((e) => setListError(errorText(e)));
  }, []);

  useEffect(() => {
    if (!selected) return;
    let current = true;
    setText(null);
    setReadError(null);
    setCopy("idle");
    readLog(selected)
      .then((t) => current && setText(t))
      .catch((e) => current && setReadError(errorText(e)));
    return () => {
      current = false;
    };
  }, [selected]);

  const tick = (name: string) => {
    const next = new Set(ticked);
    if (!next.delete(name)) next.add(name);
    setTicked(next);
  };

  const deleteTicked = async () => {
    setConfirming(false);
    setDeleting(true);
    setDeleteError(null);
    const failed = new Map<string, string>();
    for (const name of ticked) await deleteLog(name).catch((e) => failed.set(name, errorText(e)));
    const left = logs?.filter((l) => !ticked.has(l.name) || failed.has(l.name)) ?? [];
    setLogs(left);
    setTicked(new Set(failed.keys()));
    if (!left.some((l) => l.name === selected)) setSelected(left[0]?.name ?? null);
    if (failed.size > 0) setDeleteError(`Couldn't delete ${count(failed.size)}: ${[...failed.values()][0]}`);
    setDeleting(false);
  };

  const openFolder = async () => {
    setFolderError(null);
    try {
      await openLogsFolder();
    } catch (e) {
      setFolderError(errorText(e));
    }
  };

  const copyLog = async () => {
    if (text === null) return;
    try {
      await copyText(text);
      setCopy("copied");
    } catch {
      setCopy("failed");
    }
  };

  return (
    <>
      <PageHeader
        title="Logs"
        description="Logs from your last 20 refresh runs."
        actions={
          <Button color="alternative" onClick={() => void openFolder()}>
            Open logs folder
          </Button>
        }
      />
      {folderError && <p role="alert" className="mt-3 text-sm text-danger">Couldn't open the logs folder. {folderError}</p>}
      {listError && (
        <p role="alert" className="mt-4 flex items-center gap-1.5 text-danger">
          <CircleAlert aria-hidden="true" className="size-4 shrink-0" />
          {listError}
        </p>
      )}
      {deleteError && (
        <p role="alert" className="mt-4 flex items-center gap-1.5 text-danger">
          <CircleAlert aria-hidden="true" className="size-4 shrink-0" />
          {deleteError}
        </p>
      )}
      {logs?.length === 0 && <p className="mt-4 text-muted">No refresh runs logged yet.</p>}
      {logs && logs.length > 0 && (
        <div className="mt-4 grid grid-cols-[300px_minmax(0,1fr)] gap-4">
          <div className="self-start overflow-hidden rounded-xl border border-border bg-paper">
            <div className="flex items-center gap-2 border-b border-border px-3 py-2">
              <Checkbox
                id="all-logs"
                disabled={deleting || deletable.length === 0}
                checked={deletable.length > 0 && ticked.size === deletable.length}
                onChange={(e) => setTicked(new Set(e.target.checked ? deletable.map((l) => l.name) : []))}
              />
              <Label htmlFor="all-logs" className="flex-1">Select all</Label>
              <Button color="alternative" size="xs" disabled={deleting || ticked.size === 0} onClick={() => setConfirming(true)}>
                {ticked.size === 0 ? "Delete" : `Delete ${count(ticked.size)}`}
              </Button>
            </div>
            <ul aria-label="Refresh runs">
              {logs.map((l) => {
                const { label, Icon, tone } = OUTCOME[l.outcome];
                const current = l.name === selected;
                return (
                  <li key={l.name} className={`flex items-center border-b border-border pl-3 last:border-b-0 ${current ? "bg-primary-soft" : ""}`}>
                    <Checkbox
                      aria-label={`Select ${logDate(l.name)}`}
                      disabled={deleting || l.name === writing}
                      checked={ticked.has(l.name)}
                      onChange={() => tick(l.name)}
                    />
                    <button
                      type="button"
                      aria-current={current ? "true" : undefined}
                      onClick={() => setSelected(l.name)}
                      className={`flex w-full items-center gap-2 px-3 py-2.5 text-left text-sm focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-primary ${current ? "bg-primary-soft text-primary-strong" : "text-ink hover:bg-fog"}`}
                    >
                      <span className="flex-1">{logDate(l.name)}</span>
                      <span className="flex items-center gap-1 text-muted">
                        <Icon aria-hidden="true" className={`size-4 shrink-0 ${tone}`} />
                        {label}
                      </span>
                    </button>
                  </li>
                );
              })}
            </ul>
          </div>
          <section aria-label="Log" className="flex min-w-0 flex-col rounded-xl border border-border bg-paper">
            <div className="flex items-center gap-3 border-b border-border px-4 py-2.5">
              <span className="flex-1 truncate font-mono text-sm text-ink">{selected}</span>
              <span role="status" className={`text-sm ${copy === "failed" ? "text-danger" : "text-success"}`}>
                {copy === "copied" ? "Copied" : copy === "failed" ? "Couldn't copy the log." : ""}
              </span>
              <Button color="alternative" size="xs" disabled={text === null} onClick={() => void copyLog()}>
                Copy
              </Button>
            </div>
            {readError ? (
              <p role="alert" className="p-4 text-danger">{readError}</p>
            ) : (
              <pre className="max-h-[calc(100vh-14rem)] overflow-auto whitespace-pre p-4 font-mono text-code text-ink">
                {text ?? ""}
              </pre>
            )}
          </section>
        </div>
      )}
      <Modal show={confirming} onClose={() => setConfirming(false)}>
        <ModalHeader>{`Delete ${count(ticked.size)}?`}</ModalHeader>
        <ModalBody>
          <div className="space-y-4 text-sm text-ink">
            <p>This can't be undone.</p>
            <div className="flex justify-end gap-2">
              <Button color="alternative" onClick={() => setConfirming(false)}>
                Cancel
              </Button>
              <Button color="failure" onClick={() => void deleteTicked()}>
                {`Delete ${count(ticked.size)}`}
              </Button>
            </div>
          </div>
        </ModalBody>
      </Modal>
    </>
  );
}
