import { beforeEach, expect, it, vi } from "vitest";

vi.mock("../lib/exporterClient", () => ({
  checkSqlpackage: vi.fn(),
  connectionsExist: vi.fn(),
  unlockConnections: vi.fn(),
  saveConnections: vi.fn(),
  resetConnections: vi.fn(),
  loadUnticked: vi.fn(),
  saveUnticked: vi.fn(),
  listTables: vi.fn(),
  startRefresh: vi.fn(),
  onRefreshProgress: vi.fn(),
}));

import * as client from "../lib/exporterClient";
import type { Connection } from "../lib/exporterClient";
import { useExporterStore } from "./exporterStore";

const m = vi.mocked(client);
const conn = (server: string): Connection => ({ server, database: "d", auth: "sql", trustServerCertificate: false });
const table = (name: string) => ({ schema: "dbo", name, rowCount: 1 });

beforeEach(() => {
  vi.resetAllMocks();
  m.onRefreshProgress.mockResolvedValue(() => {});
  useExporterStore.setState(useExporterStore.getInitialState(), true);
});

it("startup marks missing sqlpackage", async () => {
  m.checkSqlpackage.mockResolvedValue(null);
  m.connectionsExist.mockResolvedValue(false);
  await useExporterStore.getState().startup();
  expect(useExporterStore.getState().sqlpackage).toBe("missing");
});

it("startup locks when file exists", async () => {
  m.checkSqlpackage.mockResolvedValue("/sqlpackage");
  m.connectionsExist.mockResolvedValue(true);
  await useExporterStore.getState().startup();
  expect(useExporterStore.getState().lock).toBe("locked");
});

it("startup decides lock only once", async () => {
  m.checkSqlpackage.mockResolvedValue("/sqlpackage");
  m.connectionsExist.mockResolvedValue(false);
  await useExporterStore.getState().startup();
  expect(useExporterStore.getState().lock).toBe("none");
  m.connectionsExist.mockResolvedValue(true);
  await useExporterStore.getState().startup();
  expect(useExporterStore.getState().lock).toBe("none");
});

it("unlock fills connections", async () => {
  const source = conn("a");
  const destination = conn("b");
  m.unlockConnections.mockResolvedValue({ source, destination });
  await useExporterStore.getState().unlock("pw");
  const s = useExporterStore.getState();
  expect([s.source, s.destination, s.lock]).toEqual([source, destination, "unlocked"]);
});

it("loadTables applies saved unticked case-insensitively", async () => {
  m.listTables.mockResolvedValue([table("Customer"), table("New")]);
  m.loadUnticked.mockResolvedValue(["dbo.customer", "dbo.Gone"]);
  await useExporterStore.getState().loadTables();
  expect([...useExporterStore.getState().unticked]).toEqual(["dbo.Customer"]);
});

it("refresh saves selections then asks for password", async () => {
  useExporterStore.setState({ tables: [table("A"), table("B")], unticked: new Set(["dbo.B"]) });
  m.startRefresh.mockResolvedValue({ skipped: [], tablesCopied: 1, rowsCopied: 1, tablesSkipped: [] });
  m.saveUnticked.mockResolvedValue();
  m.saveConnections.mockRejectedValue({ kind: "password_required" });
  await useExporterStore.getState().refresh();
  const s = useExporterStore.getState();
  expect(m.startRefresh).toHaveBeenCalledWith(s.source, s.destination, ["dbo.A"]);
  expect(m.saveUnticked).toHaveBeenCalledWith(s.source, ["dbo.B"]);
  expect(s.needsPassword).toBe(true);
  expect(s.run.status).toBe("done");
});

it("refresh failure keeps settings unsaved", async () => {
  m.startRefresh.mockRejectedValue({ kind: "refresh_failed", step: "data", table: null, message: "x", output: null });
  await useExporterStore.getState().refresh();
  expect(useExporterStore.getState().run.status).toBe("failed");
  expect(m.saveUnticked).not.toHaveBeenCalled();
  expect(m.saveConnections).not.toHaveBeenCalled();
});

it("refresh records progress events and unlistens", async () => {
  const unlisten = vi.fn();
  let emit: (e: client.RefreshEvent) => void = () => {};
  m.onRefreshProgress.mockImplementation(async (cb) => ((emit = cb), unlisten));
  m.startRefresh.mockImplementation(async () => {
    emit({ kind: "step", step: "extract" });
    return { skipped: [], tablesCopied: 0, rowsCopied: 0, tablesSkipped: [] };
  });
  await useExporterStore.getState().refresh();
  expect(useExporterStore.getState().run.events).toEqual([{ kind: "step", step: "extract" }]);
  expect(unlisten).toHaveBeenCalled();
});
