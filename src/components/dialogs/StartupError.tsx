import { CircleAlert } from "lucide-react";
import { useExporterStore } from "../../stores/exporterStore";

/** Danger text for a failed startup check; renders nothing when there is no error. */
export default function StartupError() {
  const error = useExporterStore((s) => s.startupError);
  if (!error) return null;
  const detail = "message" in error && error.message ? ` ${error.message}` : "";
  return (
    <p role="alert" className="flex items-center gap-1.5 text-sm text-danger">
      <CircleAlert aria-hidden="true" className="size-4 shrink-0" />
      Couldn't check your setup.{detail}
    </p>
  );
}
