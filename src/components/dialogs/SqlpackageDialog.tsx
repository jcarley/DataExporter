import { Button, Modal, ModalBody, ModalHeader } from "flowbite-react";
import { openSqlpackageDownload } from "../../lib/exporterClient";
import { useExporterStore } from "../../stores/exporterStore";
import StartupError from "./StartupError";

/** Blocking install prompt: no close button or backdrop dismiss while sqlpackage is missing. */
export default function SqlpackageDialog() {
  const missing = useExporterStore((s) => s.sqlpackage === "missing");
  const startup = useExporterStore((s) => s.startup);

  return (
    <Modal show={missing} dismissible={false} onClose={() => {}}>
      <ModalHeader theme={{ close: { base: "hidden" } }}>sqlpackage is not installed</ModalHeader>
      <ModalBody className="space-y-4 text-sm text-ink">
        <p>
          DataExporter uses Microsoft's sqlpackage tool to copy the database schema. Install it with one of these
          options, then select Check again.
        </p>
        <ol className="list-decimal space-y-3 pl-5">
          <li>
            <code className="select-all rounded-lg bg-fog px-2 py-1 font-mono text-code">
              dotnet tool install -g microsoft.sqlpackage
            </code>
          </li>
          <li>
            <button
              type="button"
              onClick={() => void openSqlpackageDownload()}
              className="rounded-lg text-primary underline focus-visible:outline-2 focus-visible:outline-primary"
            >
              Download sqlpackage from Microsoft
            </button>
          </li>
        </ol>
        <StartupError />
        <div className="flex justify-end">
          <Button onClick={() => void startup()}>Check again</Button>
        </div>
      </ModalBody>
    </Modal>
  );
}
