import { beforeEach, expect, it, vi } from "vitest";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

import { startRefresh, type Connection } from "./exporterClient";
import { toAppError } from "./ipc";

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
