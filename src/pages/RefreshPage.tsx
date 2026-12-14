import { useEffect } from "react";
import PageHeader from "../components/PageHeader";
import SqlpackageDialog from "../components/dialogs/SqlpackageDialog";
import UnlockDialog from "../components/dialogs/UnlockDialog";
import { useExporterStore } from "../stores/exporterStore";

export default function RefreshPage() {
  const startup = useExporterStore((s) => s.startup);
  useEffect(() => {
    void startup();
  }, [startup]);

  return (
    <>
      <PageHeader
        title="Refresh local database"
        description="Rebuild your local database from the test server."
      />
      <SqlpackageDialog />
      <UnlockDialog />
    </>
  );
}
