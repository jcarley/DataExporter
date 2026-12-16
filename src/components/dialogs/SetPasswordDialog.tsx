import { Button, Label, Modal, ModalBody, ModalHeader, TextInput } from "flowbite-react";
import { CircleAlert } from "lucide-react";
import { useState, type FormEvent } from "react";
import { errorText } from "../../lib/ipc";
import { useExporterStore } from "../../stores/exporterStore";

export default function SetPasswordDialog() {
  const name = useExporterStore((s) => s.pendingSave);
  const saveSetup = useExporterStore((s) => s.saveSetup);
  const cancel = useExporterStore((s) => s.cancelPendingSave);
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  const reset = () => {
    setPassword("");
    setConfirm("");
    setError(null);
  };
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (name === null || saving) return;
    setError(null);
    setSaving(true);
    try {
      await saveSetup(name, password);
      reset();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal show={name !== null} dismissible={false} onClose={() => {}}>
      <ModalHeader theme={{ close: { base: "hidden" } }}>Protect your saved setups</ModalHeader>
      <ModalBody>
        <form onSubmit={(e) => void submit(e)} className="space-y-4">
          <p className="text-sm text-ink">
            Choose one password to encrypt all your setups. There&apos;s no way to recover it. If you forget it,
            you&apos;ll need to enter your setups again (the last table selection for each database is kept).
          </p>
          <div className="space-y-2">
            <Label htmlFor="new-password">Password</Label>
            <TextInput id="new-password" type="password" autoFocus value={password} onChange={(e) => setPassword(e.target.value)} />
          </div>
          <div className="space-y-2">
            <Label htmlFor="confirm-password">Confirm password</Label>
            <TextInput id="confirm-password" type="password" value={confirm} onChange={(e) => setConfirm(e.target.value)} />
            {error && (
              <p role="alert" className="flex items-center gap-1.5 text-sm text-danger">
                <CircleAlert aria-hidden="true" className="size-4 shrink-0" />
                {error}
              </p>
            )}
          </div>
          <div className="flex justify-end gap-2">
            <Button
              color="alternative"
              onClick={() => {
                reset();
                cancel();
              }}
            >
              Cancel
            </Button>
            <Button type="submit" disabled={saving || !password || password !== confirm}>
              Save
            </Button>
          </div>
        </form>
      </ModalBody>
    </Modal>
  );
}
