import { Button, Label, Modal, ModalBody, ModalHeader, TextInput } from "flowbite-react";
import { useState } from "react";

interface Props {
  suggested: string;
  /** Names already in use. */
  taken: string[];
  onCancel: () => void;
  onSave: (name: string) => void;
}

/** Mounted only while open, so the suggested name is fresh each time. */
export default function SaveAsDialog({ suggested, taken, onCancel, onSave }: Props) {
  const [typed, setTyped] = useState(suggested);
  const name = typed.trim();
  const used = taken.some((t) => t.toLowerCase() === name.toLowerCase());
  return (
    <Modal show onClose={onCancel}>
      <ModalHeader>Save setup</ModalHeader>
      <ModalBody>
        <form
          className="space-y-4 text-sm text-ink"
          onSubmit={(e) => {
            e.preventDefault();
            if (name && !used) onSave(name);
          }}
        >
          <div className="space-y-2">
            <Label htmlFor="setup-name">Name</Label>
            <TextInput
              id="setup-name"
              autoComplete="off"
              autoFocus
              aria-describedby="setup-name-note"
              value={typed}
              onChange={(e) => setTyped(e.target.value)}
            />
            <p id="setup-name-note" role="status" className="min-h-5 text-danger">
              {used && "A setup with this name already exists."}
            </p>
          </div>
          <div className="flex justify-end gap-2">
            <Button color="alternative" onClick={onCancel}>
              Cancel
            </Button>
            <Button type="submit" disabled={!name || used}>
              Save
            </Button>
          </div>
        </form>
      </ModalBody>
    </Modal>
  );
}
