import { Button, Label, Modal, ModalBody, ModalHeader, TextInput } from "flowbite-react";
import { useState } from "react";
import { useExporterStore } from "../../stores/exporterStore";

interface Props {
  open: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}

export default function ConfirmDropDialog({ open, onCancel, onConfirm }: Props) {
  const source = useExporterStore((s) => s.source);
  const destination = useExporterStore((s) => s.destination);
  const [typed, setTyped] = useState("");
  const close = () => {
    setTyped("");
    onCancel();
  };
  return (
    <Modal show={open} onClose={close}>
      <ModalHeader>Replace local database?</ModalHeader>
      <ModalBody>
        <form
          className="space-y-4 text-sm text-ink"
          onSubmit={(e) => {
            e.preventDefault();
            if (typed === destination.database) {
              setTyped("");
              onConfirm();
            }
          }}
        >
          <p>
            This will delete <span className="font-mono">{destination.database}</span> on{" "}
            <span className="font-mono">{destination.server}</span> and rebuild it from{" "}
            <span className="font-mono">{source.database}</span> on <span className="font-mono">{source.server}</span>.
            Anything you changed locally will be lost.
          </p>
          <div className="space-y-2">
            <Label htmlFor="confirm-db">{`Type ${destination.database} to confirm`}</Label>
            <TextInput id="confirm-db" className="font-mono" autoComplete="off" autoFocus value={typed} onChange={(e) => setTyped(e.target.value)} />
          </div>
          <div className="flex justify-end gap-2">
            <Button color="alternative" onClick={close}>
              Cancel
            </Button>
            <Button type="submit" color="failure" disabled={typed !== destination.database}>
              Replace database
            </Button>
          </div>
        </form>
      </ModalBody>
    </Modal>
  );
}
