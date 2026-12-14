import { Button, Checkbox, Label, Select, TextInput } from "flowbite-react";
import { CircleAlert, CircleCheck, Database } from "lucide-react";
import { useId, useRef, useState } from "react";
import { testConnection, type Auth, type Connection } from "../lib/exporterClient";
import { toAppError } from "../lib/ipc";

interface Props {
  title: string;
  value: Connection;
  onChange: (c: Connection) => void;
  /** Runs after a successful test (the source card loads its tables). Rejections show in the card. */
  onConnected?: () => Promise<void>;
}

type Status = { kind: "ok" } | { kind: "error"; message: string } | null;

function messageOf(e: unknown): string {
  const err = toAppError(e);
  return "message" in err && err.message ? err.message : "Something went wrong. Try again.";
}

export default function ConnectionCard({ title, value, onChange, onConnected }: Props) {
  const id = useId();
  const [status, setStatus] = useState<Status>(null);
  const [testing, setTesting] = useState(false);
  const inflight = useRef(false);
  const run = useRef(0); // bumped by every edit and test; results of older runs are dropped

  const edit = (patch: Partial<Connection>) => {
    run.current++;
    setStatus(null);
    onChange({ ...value, ...patch });
  };

  const test = async () => {
    if (inflight.current) return;
    inflight.current = true;
    const mine = ++run.current;
    setStatus(null);
    setTesting(true);
    try {
      await testConnection(value);
      if (mine !== run.current) return;
      setStatus({ kind: "ok" });
      await onConnected?.();
    } catch (e) {
      if (mine === run.current) setStatus({ kind: "error", message: messageOf(e) });
    } finally {
      inflight.current = false;
      setTesting(false);
    }
  };

  const field = (name: string, label: string, input: (fid: string) => React.ReactNode) => (
    <div className="space-y-1.5">
      <Label htmlFor={`${id}-${name}`}>{label}</Label>
      {input(`${id}-${name}`)}
    </div>
  );

  return (
    <section aria-label={title} className="rounded-xl border border-border bg-paper p-4">
      <div className="flex items-center gap-3">
        <span className="flex size-8 items-center justify-center rounded-lg border border-border text-muted">
          <Database aria-hidden="true" className="size-4" />
        </span>
        <h2 className="flex-1 text-[15px] font-semibold text-ink">{title}</h2>
        <Button color="alternative" onClick={() => void test()} aria-disabled={testing || undefined}>
          Test connection
        </Button>
      </div>
      <div className="mt-4 grid grid-cols-2 gap-3">
        {field("server", "Server", (fid) => (
          <TextInput id={fid} className="font-mono" value={value.server} onChange={(e) => edit({ server: e.target.value })} />
        ))}
        {field("database", "Database", (fid) => (
          <TextInput id={fid} className="font-mono" value={value.database} onChange={(e) => edit({ database: e.target.value })} />
        ))}
        {field("auth", "Authentication", (fid) => (
          <Select id={fid} value={value.auth} onChange={(e) => edit({ auth: e.target.value as Auth })}>
            <option value="sql">SQL Server login</option>
            <option value="windows">Windows</option>
          </Select>
        ))}
        {value.auth === "sql" && (
          <>
            {field("username", "Username", (fid) => (
              <TextInput id={fid} autoComplete="off" value={value.username ?? ""} onChange={(e) => edit({ username: e.target.value })} />
            ))}
            {field("password", "Password", (fid) => (
              <TextInput id={fid} type="password" autoComplete="off" value={value.password ?? ""} onChange={(e) => edit({ password: e.target.value })} />
            ))}
          </>
        )}
      </div>
      <div className="mt-3 flex items-center gap-2">
        <Checkbox
          id={`${id}-trust`}
          checked={value.trustServerCertificate}
          onChange={(e) => edit({ trustServerCertificate: e.target.checked })}
        />
        <Label htmlFor={`${id}-trust`}>Trust server certificate</Label>
      </div>
      <div role="status" className="mt-3 min-h-5 text-sm">
        {status?.kind === "ok" && (
          <p className="flex items-center gap-1.5 text-success">
            <CircleCheck aria-hidden="true" className="size-4 shrink-0" />
            Connected
          </p>
        )}
        {status?.kind === "error" && (
          <p className="flex items-center gap-1.5 text-danger">
            <CircleAlert aria-hidden="true" className="size-4 shrink-0" />
            {status.message}
          </p>
        )}
      </div>
    </section>
  );
}
