import { Button } from "flowbite-react";
import { CircleAlert, CircleCheck, CircleDashed } from "lucide-react";
import { useEffect, useState } from "react";
import PageHeader from "../components/PageHeader";
import { copyText, listLogs, openLogsFolder, readLog } from "../lib/exporterClient";
import type { LogEntry, LogOutcome } from "../lib/exporterClient";
import { toAppError } from "../lib/ipc";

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

const message = (e: unknown) => {
  const err = toAppError(e);
  return "message" in err ? err.message : "Couldn't read the logs.";
};

export default function LogsPage() {
  const [logs, setLogs] = useState<LogEntry[] | null>(null);
  const [listError, setListError] = useState<string | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [text, setText] = useState<string | null>(null);
  const [readError, setReadError] = useState<string | null>(null);
  const [folderFailed, setFolderFailed] = useState(false);
  const [copy, setCopy] = useState<"idle" | "copied" | "failed">("idle");

  useEffect(() => {
    listLogs()
      .then((l) => {
        setLogs(l);
        setSelected(l[0]?.name ?? null);
      })
      .catch((e) => setListError(message(e)));
  }, []);

  useEffect(() => {
    if (!selected) return;
    let current = true;
    setText(null);
    setReadError(null);
    setCopy("idle");
    readLog(selected)
      .then((t) => current && setText(t))
      .catch((e) => current && setReadError(message(e)));
    return () => {
      current = false;
    };
  }, [selected]);

  const openFolder = async () => {
    setFolderFailed(false);
    try {
      await openLogsFolder();
    } catch {
      setFolderFailed(true);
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
      {folderFailed && <p role="alert" className="mt-3 text-sm text-danger">Couldn't open the logs folder.</p>}
      {listError && (
        <p role="alert" className="mt-4 flex items-center gap-1.5 text-danger">
          <CircleAlert aria-hidden="true" className="size-4 shrink-0" />
          {listError}
        </p>
      )}
      {logs?.length === 0 && <p className="mt-4 text-muted">No refresh runs logged yet.</p>}
      {logs && logs.length > 0 && (
        <div className="mt-4 grid grid-cols-[300px_minmax(0,1fr)] gap-4">
          <ul aria-label="Refresh runs" className="self-start overflow-hidden rounded-xl border border-border bg-paper">
            {logs.map((l) => {
              const { label, Icon, tone } = OUTCOME[l.outcome];
              const current = l.name === selected;
              return (
                <li key={l.name} className="border-b border-border last:border-b-0">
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
    </>
  );
}
