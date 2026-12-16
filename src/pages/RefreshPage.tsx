import { Button } from "flowbite-react";
import { CircleAlert } from "lucide-react";
import { useEffect, useState } from "react";
import RunPanel from "../components/RunPanel";
import ConfirmDropDialog from "../components/dialogs/ConfirmDropDialog";
import SetPasswordDialog from "../components/dialogs/SetPasswordDialog";
import { checkDestination } from "../lib/exporterClient";
import { errorText } from "../lib/ipc";
import ConnectionCard from "../components/ConnectionCard";
import PageHeader from "../components/PageHeader";
import SetupBar from "../components/SetupBar";
import SqlpackageDialog from "../components/dialogs/SqlpackageDialog";
import StartupError from "../components/dialogs/StartupError";
import TableList from "../components/TableList";
import UnlockDialog from "../components/dialogs/UnlockDialog";
import { useExporterStore } from "../stores/exporterStore";

export default function RefreshPage() {
  const startup = useExporterStore((s) => s.startup);
  const failed = useExporterStore((s) => s.startupError !== undefined && s.sqlpackage !== "missing");
  const source = useExporterStore((s) => s.source);
  const destination = useExporterStore((s) => s.destination);
  const setSource = useExporterStore((s) => s.setSource);
  const setDestination = useExporterStore((s) => s.setDestination);
  const loadTables = useExporterStore((s) => s.loadTables);
  const tablesLoaded = useExporterStore((s) => s.tablesFor === s.source);
  const refresh = useExporterStore((s) => s.refresh);
  const running = useExporterStore((s) => s.run.status === "running");
  const opened = useExporterStore((s) => s.opened);
  const [confirming, setConfirming] = useState(false);
  const [blocked, setBlocked] = useState<string | null>(null);
  const incomplete = !tablesLoaded || !source.server || !source.database || !destination.server || !destination.database;

  const start = async () => {
    setBlocked(null);
    try {
      await checkDestination(source, destination);
      setConfirming(true);
    } catch (e) {
      setBlocked(errorText(e));
    }
  };

  useEffect(() => {
    void startup();
  }, [startup]);

  return (
    <>
      <PageHeader
        title="Refresh local database"
        description="Rebuild your local database from the test server."
        actions={
          <Button onClick={() => void start()} disabled={running || incomplete}>
            Refresh local database
          </Button>
        }
      />
      {blocked && (
        <p role="alert" className="mt-4 flex items-center gap-1.5 text-sm text-danger">
          <CircleAlert aria-hidden="true" className="size-4 shrink-0" />
          {blocked}
        </p>
      )}
      {failed && (
        <div className="mt-4 flex items-center gap-3">
          <StartupError />
          <Button color="alternative" onClick={() => void startup()}>
            Try again
          </Button>
        </div>
      )}
      <div className="mt-4">
        <SetupBar />
      </div>
      {/* Locked during a run, so the screen keeps showing what it is using. */}
      <fieldset disabled={running} aria-label="Connections" className="mt-4 grid min-w-0 grid-cols-2 gap-4">
        <ConnectionCard key={`source-${opened}`} title="Source (test)" value={source} onChange={setSource} onConnected={loadTables} />
        <ConnectionCard key={`destination-${opened}`} title="Destination (local)" value={destination} onChange={setDestination} />
      </fieldset>
      <div className="mt-4">
        <TableList />
      </div>
      <div className="mt-4">
        <RunPanel />
      </div>
      <ConfirmDropDialog
        open={confirming}
        onCancel={() => setConfirming(false)}
        onConfirm={() => {
          setConfirming(false);
          void refresh();
        }}
      />
      <SetPasswordDialog />
      <SqlpackageDialog />
      <UnlockDialog />
    </>
  );
}
