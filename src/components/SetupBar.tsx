import { Button, Label, Modal, ModalBody, ModalHeader, Select } from "flowbite-react";
import { CircleAlert } from "lucide-react";
import { useState } from "react";
import { errorText } from "../lib/ipc";
import { isDirty, useExporterStore } from "../stores/exporterStore";
import SaveAsDialog from "./dialogs/SaveAsDialog";

/** `open.name` is the setup to switch to; null is a new one. */
type Asking = { kind: "name" } | { kind: "delete" } | { kind: "open"; name: string | null } | null;

export default function SetupBar() {
  const setups = useExporterStore((s) => s.setups);
  const setup = useExporterStore((s) => s.setup);
  const source = useExporterStore((s) => s.source);
  const dirty = useExporterStore(isDirty);
  const running = useExporterStore((s) => s.run.status === "running");
  // Until startup knows whether a saved file exists, saving could overwrite one unread.
  const ready = useExporterStore((s) => s.lock === "none" || s.lock === "unlocked");
  const openSetup = useExporterStore((s) => s.openSetup);
  const saveSetup = useExporterStore((s) => s.saveSetup);
  const deleteSetup = useExporterStore((s) => s.deleteSetup);
  const [asking, setAsking] = useState<Asking>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const write = async (action: () => Promise<void>) => {
    setAsking(null);
    setError(null);
    setSaving(true);
    try {
      await action();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setSaving(false);
    }
  };
  const open = (name: string | null) => {
    setAsking(null);
    setError(null);
    void openSetup(name);
  };
  const close = () => setAsking(null);

  return (
    <section aria-label="Saved setups" className="rounded-xl border border-border bg-paper p-4">
      <fieldset disabled={running || saving || !ready} className="flex min-w-0 items-center gap-2">
        <Label htmlFor="setup-picker">Setup</Label>
        <Select
          id="setup-picker"
          className="w-72"
          value={setup ?? ""}
          onChange={(e) => {
            const name = e.target.value || null;
            if (dirty) setAsking({ kind: "open", name });
            else open(name);
          }}
        >
          <option value="">New setup</option>
          {setups
            .map((s) => s.name)
            .sort((a, b) => a.localeCompare(b))
            .map((name) => (
              <option key={name} value={name}>
                {name}
              </option>
            ))}
        </Select>
        <p role="status" className="flex-1 text-sm text-muted">
          {saving ? "Saving…" : dirty ? "Unsaved changes" : setup !== null && "Saved"}
        </p>
        <Button color="alternative" disabled={setup === null} onClick={() => setAsking({ kind: "delete" })}>
          Delete
        </Button>
        <Button color="alternative" onClick={() => setAsking({ kind: "name" })}>
          Save as…
        </Button>
        <Button
          color="alternative"
          disabled={!dirty}
          onClick={() => (setup === null ? setAsking({ kind: "name" }) : void write(() => saveSetup(setup)))}
        >
          Save
        </Button>
      </fieldset>
      {error && (
        <p role="alert" className="mt-3 flex items-center gap-1.5 text-sm text-danger">
          <CircleAlert aria-hidden="true" className="size-4 shrink-0" />
          {`Couldn't save your setups: ${error}`}
        </p>
      )}
      {asking?.kind === "name" && (
        <SaveAsDialog
          suggested={setup === null ? source.database : ""}
          taken={setups.map((s) => s.name)}
          onCancel={close}
          onSave={(name) => void write(() => saveSetup(name))}
        />
      )}
      <Modal show={asking?.kind === "delete" || asking?.kind === "open"} onClose={close}>
        <ModalHeader>{asking?.kind === "delete" ? "Delete this setup?" : "Discard unsaved changes?"}</ModalHeader>
        <ModalBody>
          <div className="space-y-4 text-sm text-ink">
            <p>
              {asking?.kind === "delete"
                ? `"${setup}" will be deleted. Your databases are not affected.`
                : "Opening another setup replaces the connections and table choices on screen."}
            </p>
            <div className="flex justify-end gap-2">
              <Button color="alternative" onClick={close}>
                Cancel
              </Button>
              <Button
                color="failure"
                onClick={() => {
                  if (asking?.kind === "open") open(asking.name);
                  else void write(deleteSetup);
                }}
              >
                {asking?.kind === "delete" ? "Delete setup" : "Discard changes"}
              </Button>
            </div>
          </div>
        </ModalBody>
      </Modal>
    </section>
  );
}
