import { Button, Label, Modal, ModalBody, ModalHeader, TextInput } from "flowbite-react";
import { CircleAlert } from "lucide-react";
import { useState, type FormEvent } from "react";
import { toAppError } from "../../lib/ipc";
import { useExporterStore } from "../../stores/exporterStore";

export default function SetPasswordDialog() {
  const open = useExporterStore((s) => s.needsPassword);
  const savePassword = useExporterStore((s) => s.savePassword);
  const clearNeedsPassword = useExporterStore((s) => s.clearNeedsPassword);
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [error, setError] = useState<string | null>(null);

  const reset = () => {
    setPassword("");
    setConfirm("");
    setError(null);
  };
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    try {
      await savePassword(password);
      reset();
    } catch (err) {
      const a = toAppError(err);
      setError("message" in a && a.message ? a.message : "Something went wrong. Try again.");
    }
  };

  return (
    <Modal show={open} dismissible={false} onClose={() => {}}>
      <ModalHeader theme={{ close: { base: "hidden" } }}>Protect your saved connections</ModalHeader>
      <ModalBody>
        <form onSubmit={(e) => void submit(e)} className="space-y-4">
          <p className="text-sm text-ink">
            Choose a password to encrypt your connection details. There&apos;s no way to recover it. If you forget it,
            you&apos;ll need to enter your connections again (your table selections are kept).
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
                clearNeedsPassword();
              }}
            >
              Skip
            </Button>
            <Button type="submit" disabled={!password || password !== confirm}>
              Save
            </Button>
          </div>
        </form>
      </ModalBody>
    </Modal>
  );
}
