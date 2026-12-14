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
  revealLog: vi.fn(),
}));

import * as client from "../lib/exporterClient";
import type { Connection } from "../lib/exporterClient";
import { applyEvent, useExporterStore } from "./exporterStore";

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

it("unlock fills connections and loads the source's tables", async () => {
  const source = conn("a");
  const destination = conn("b");
  m.unlockConnections.mockResolvedValue({ source, destination });
  m.listTables.mockResolvedValue([table("A")]);
  m.loadUnticked.mockResolvedValue(["dbo.A"]);
  await useExporterStore.getState().unlock("pw");
  const s = useExporterStore.getState();
  expect([s.source, s.destination, s.lock]).toEqual([source, destination, "unlocked"]);
  expect(m.listTables).toHaveBeenCalledWith(source);
  expect(s.tables).toEqual([table("A")]);
  expect([...s.unticked]).toEqual(["dbo.A"]);
  expect(s.tablesFor).toBe(source);
});

it("unlock stays unlocked and shows a table load failure", async () => {
  m.unlockConnections.mockResolvedValue({ source: conn("a"), destination: conn("b") });
  m.listTables.mockRejectedValue({ kind: "connection", message: "refused" });
  m.loadUnticked.mockResolvedValue([]);
  await useExporterStore.getState().unlock("pw");
  const s = useExporterStore.getState();
  expect(s.lock).toBe("unlocked");
  expect(s.tablesError).toEqual({ kind: "connection", message: "refused" });
  expect(s.tablesFor).toBeNull();
});

it("editing the source invalidates the loaded tables", async () => {
  m.listTables.mockResolvedValue([table("A")]);
  m.loadUnticked.mockResolvedValue([]);
  await useExporterStore.getState().loadTables();
  expect(useExporterStore.getState().tablesFor).toBe(useExporterStore.getState().source);
  useExporterStore.getState().setSource(conn("other"));
  const s = useExporterStore.getState();
  expect(s.tablesFor).not.toBe(s.source);
});

it("loadTables drops a result for a source edited meanwhile", async () => {
  let resolve: (t: ReturnType<typeof table>[]) => void = () => {};
  m.listTables.mockReturnValue(new Promise((r) => (resolve = r)));
  m.loadUnticked.mockResolvedValue([]);
  const loading = useExporterStore.getState().loadTables();
  useExporterStore.getState().setSource(conn("other"));
  resolve([table("A")]);
  await loading;
  expect(useExporterStore.getState().tables).toEqual([]);
  expect(useExporterStore.getState().tablesFor).toBeNull();
});

it("refresh does nothing until tables are loaded for the current source", async () => {
  useExporterStore.setState({ tables: [table("A")], unticked: new Set(["dbo.A"]) });
  await useExporterStore.getState().refresh();
  expect(m.startRefresh).not.toHaveBeenCalled();
  expect(m.saveUnticked).not.toHaveBeenCalled();
  expect(useExporterStore.getState().run.status).toBe("idle");
});

it("loadTables applies saved unticked case-insensitively", async () => {
  m.listTables.mockResolvedValue([table("Customer"), table("New")]);
  m.loadUnticked.mockResolvedValue(["dbo.customer", "dbo.Gone"]);
  await useExporterStore.getState().loadTables();
  expect([...useExporterStore.getState().unticked]).toEqual(["dbo.Customer"]);
});

const loaded = () => ({ tablesFor: useExporterStore.getState().source });

it("refresh saves selections then asks for password", async () => {
  useExporterStore.setState({ tables: [table("A"), table("B")], unticked: new Set(["dbo.B"]), ...loaded() });
  m.startRefresh.mockResolvedValue({ skipped: [], tablesCopied: 1, rowsCopied: 1, tablesSkipped: [], tablesRowByRow: [] });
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
  useExporterStore.setState(loaded());
  m.startRefresh.mockRejectedValue({ kind: "refresh_failed", step: "data", table: null, message: "x", output: null });
  await useExporterStore.getState().refresh();
  expect(useExporterStore.getState().run.status).toBe("failed");
  expect(m.saveUnticked).not.toHaveBeenCalled();
  expect(m.saveConnections).not.toHaveBeenCalled();
});

it("refresh folds progress events into a small state and unlistens", async () => {
  useExporterStore.setState(loaded());
  const unlisten = vi.fn();
  let emit: (e: client.RefreshEvent) => void = () => {};
  m.onRefreshProgress.mockImplementation(async (cb) => ((emit = cb), unlisten));
  m.startRefresh.mockImplementation(async () => {
    emit({ kind: "step", step: "schema" });
    emit({ kind: "schemaProgress", done: 1, total: 2 });
    emit({ kind: "step", step: "data" });
    emit({ kind: "tableStarted", table: "dbo.A", index: 1, total: 2, rowCount: 30000 });
    emit({ kind: "tableRows", table: "dbo.A", rows: 10000 });
    emit({ kind: "tableRows", table: "dbo.A", rows: 20000 });
    return { skipped: [], tablesCopied: 0, rowsCopied: 0, tablesSkipped: [], tablesRowByRow: [] };
  });
  await useExporterStore.getState().refresh();
  const run = useExporterStore.getState().run;
  expect(run.step).toBe("data");
  expect(run.schema).toEqual({ done: 1, total: 2 });
  expect(run.table).toEqual({ name: "dbo.A", index: 1, total: 2, rowCount: 30000, rows: 20000 });
  expect(Object.values(run).some(Array.isArray)).toBe(false);
  expect(unlisten).toHaveBeenCalled();
});

it("logFile event sets the log path, null included", () => {
  expect(applyEvent({ status: "running" }, { kind: "logFile", path: "/l/a.log" }).log).toBe("/l/a.log");
  expect(applyEvent({ status: "running" }, { kind: "logFile", path: null }).log).toBeNull();
});

it("an unknown event kind leaves the run unchanged", () => {
  const run = { status: "running" as const };
  expect(applyEvent(run, { kind: "future" } as unknown as client.RefreshEvent)).toBe(run);
});

it("the log survives a failed run", async () => {
  useExporterStore.setState(loaded());
  let emit: (e: client.RefreshEvent) => void = () => {};
  m.onRefreshProgress.mockImplementation(async (cb) => ((emit = cb), () => {}));
  m.startRefresh.mockImplementation(async () => {
    emit({ kind: "logFile", path: "/l/a.log" });
    throw { kind: "internal", message: "guard" };
  });
  await useExporterStore.getState().refresh();
  const run = useExporterStore.getState().run;
  expect(run.status).toBe("failed");
  expect(run.log).toBe("/l/a.log");
});
