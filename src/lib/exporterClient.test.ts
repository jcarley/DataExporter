import { beforeEach, expect, it, vi } from "vitest";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

import { startRefresh, type Connection } from "./exporterClient";
import { errorText, toAppError } from "./ipc";

beforeEach(() => invoke.mockReset());

const c = (server: string): Connection => ({ server, database: "d", auth: "sql", trustServerCertificate: false });

it("client passes camelCase args", async () => {
  invoke.mockResolvedValue({});
  const s = c("s");
  const d = c("d");
  await startRefresh(s, d, ["dbo.A"]);
  expect(invoke).toHaveBeenCalledWith("start_refresh", { source: s, destination: d, tables: ["dbo.A"] });
});

it("toAppError narrows known kinds and defaults the rest", () => {
  expect(toAppError({ kind: "connection", message: "m", extra: 1 })).toEqual({ kind: "connection", message: "m" });
  expect(toAppError({ kind: "password_required" })).toEqual({ kind: "password_required" });
  expect(toAppError("boom")).toEqual({ kind: "internal", message: "Unexpected error" });
  expect(toAppError({ kind: "nope" })).toEqual({ kind: "internal", message: "Unexpected error" });
});

it("errorText has a sentence for every kind", () => {
  const kinds = ["sqlpackage_missing", "wrong_password", "password_required", "destination_not_local", "destination_is_source"];
  const texts = kinds.map((kind) => errorText({ kind }));
  expect(new Set(texts).size).toBe(kinds.length);
  expect(texts).not.toContain("Something went wrong. Try again.");
  expect(errorText({ kind: "connection", message: "Login failed" })).toBe("Login failed");
  expect(errorText({ kind: "refresh_failed", step: "data", message: "bad row" })).toBe("bad row");
  expect(errorText({ kind: "connection", message: "" })).toBe("Something went wrong. Try again.");
  expect(errorText("boom")).toBe("Unexpected error");
});
