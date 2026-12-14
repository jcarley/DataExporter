import { Button } from "flowbite-react";
import { useEffect } from "react";
import ConnectionCard from "../components/ConnectionCard";
import PageHeader from "../components/PageHeader";
import SqlpackageDialog from "../components/dialogs/SqlpackageDialog";
import StartupError from "../components/dialogs/StartupError";
import TableList from "../components/TableList";
import UnlockDialog from "../components/dialogs/UnlockDialog";
import { useExporterStore } from "../stores/exporterStore";

export default function RefreshPage() {
  const startup = useExporterStore((s) => s.startup);
  const failed = useExporterStore((s) => s.startupError !== undefined && s.sqlpackage !== "missing");
  const { source, destination, setSource, setDestination, loadTables } = useExporterStore();
  useEffect(() => {
    void startup();
  }, [startup]);

  return (
    <>
      <PageHeader
        title="Refresh local database"
        description="Rebuild your local database from the test server."
      />
      {failed && (
        <div className="mt-4 flex items-center gap-3">
          <StartupError />
          <Button color="alternative" onClick={() => void startup()}>
            Try again
          </Button>
        </div>
      )}
      <div className="mt-4 grid grid-cols-2 gap-4">
        <ConnectionCard title="Source (test)" value={source} onChange={setSource} onConnected={loadTables} />
        <ConnectionCard title="Destination (local)" value={destination} onChange={setDestination} />
      </div>
      <div className="mt-4">
        <TableList />
      </div>
      <SqlpackageDialog />
      <UnlockDialog />
    </>
  );
}
