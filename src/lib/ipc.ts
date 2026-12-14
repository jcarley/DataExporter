// The only module that imports `invoke`. Client modules call Rust commands
// through `call`; stores narrow rejections through `toAppError`.
import { invoke } from "@tauri-apps/api/core";

/** Mirrors `AppError` in `src-tauri/src/error.rs`. */
export type AppError =
  | { kind: "sqlpackage_missing" }
  | { kind: "wrong_password" }
  | { kind: "password_required" }
  | { kind: "connection"; message: string }
  | { kind: "destination_not_local" }
  | { kind: "destination_is_source" }
  | {
      kind: "refresh_failed";
      step: string;
      table: string | null;
      message: string;
      output: string | null;
    }
  | { kind: "internal"; message: string };

/** Calls a Rust command. Rejections are passed through unchanged. */
export function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return args === undefined ? invoke<T>(command) : invoke<T>(command, args);
}

const str = (v: unknown, fallback = ""): string => (typeof v === "string" ? v : fallback);
const optStr = (v: unknown): string | null => (typeof v === "string" ? v : null);

/** Narrows an unknown rejection to a known `AppError`; anything else is `internal`. */
export function toAppError(reason: unknown): AppError {
  if (typeof reason === "object" && reason !== null && "kind" in reason) {
    const r = reason as Record<string, unknown>;
    switch (r.kind) {
      case "sqlpackage_missing":
      case "wrong_password":
      case "password_required":
      case "destination_not_local":
      case "destination_is_source":
        return { kind: r.kind };
      case "connection":
      case "internal":
        return { kind: r.kind, message: str(r.message) };
      case "refresh_failed":
        return {
          kind: "refresh_failed",
          step: str(r.step),
          table: optStr(r.table),
          message: str(r.message),
          output: optStr(r.output),
        };
    }
  }
  return { kind: "internal", message: "Unexpected error" };
}
