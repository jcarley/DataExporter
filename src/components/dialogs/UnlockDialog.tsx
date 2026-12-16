import { Button, Label, Modal, ModalBody, ModalHeader, TextInput } from "flowbite-react";
import { CircleAlert } from "lucide-react";
import { useState, type FormEvent } from "react";
import { errorText } from "../../lib/ipc";
import { useExporterStore } from "../../stores/exporterStore";

export default function UnlockDialog() {
  const open = useExporterStore((s) => s.sqlpackage === "found" && s.lock === "locked");
  const unlock = useExporterStore((s) => s.unlock);
  const startFresh = useExporterStore((s) => s.startFresh);
  const [password, setPassword] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [confirming, setConfirming] = useState(false);

  const run = async (action: () => Promise<void>) => {
    setError(null);
    try {
      await action();
    } catch (e) {
      setError(errorText(e));
      setConfirming(false);
    }
  };

  const submit = (e: FormEvent) => {
    e.preventDefault();
    void run(() => unlock(password));
  };

  return (
    <Modal show={open} dismissible={false} onClose={() => {}}>
      <ModalHeader theme={{ close: { base: "hidden" } }}>Unlock saved setups</ModalHeader>
      <ModalBody>
        {confirming ? (
          <div className="space-y-4 text-sm text-ink">
            <p>Delete all your saved setups? The last table selection for each database is kept.</p>
            <div className="flex justify-end gap-2">
              <Button color="alternative" onClick={() => setConfirming(false)}>
                Cancel
              </Button>
              <Button color="failure" onClick={() => void run(startFresh)}>
                Delete setups
              </Button>
            </div>
          </div>
        ) : (
          <form onSubmit={submit} className="space-y-4">
            <div className="space-y-2">
              <Label htmlFor="unlock-password">Password</Label>
              <TextInput
                id="unlock-password"
                type="password"
                autoFocus
                value={password}
                onChange={(e) => setPassword(e.target.value)}
              />
              {error && (
                <p role="alert" className="flex items-center gap-1.5 text-sm text-danger">
                  <CircleAlert aria-hidden="true" className="size-4 shrink-0" />
                  {error}
                </p>
              )}
            </div>
            <div className="flex justify-end gap-2">
              <Button color="alternative" onClick={() => setConfirming(true)}>
                Start fresh
              </Button>
              <Button type="submit">Unlock</Button>
            </div>
          </form>
        )}
      </ModalBody>
    </Modal>
  );
}
