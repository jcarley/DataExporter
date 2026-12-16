import { beforeEach, expect, it, vi } from "vitest";

vi.mock("../lib/exporterClient", () => ({
  checkSqlpackage: vi.fn(),
  connectionsExist: vi.fn(),
  unlockSetups: vi.fn(),
  saveSetups: vi.fn(),
  resetConnections: vi.fn(),
  loadUnticked: vi.fn(),
  saveUnticked: vi.fn(),
  listTables: vi.fn(),
  startRefresh: vi.fn(),
  onRefreshProgress: vi.fn(),
  revealLog: vi.fn(),
}));

import * as client from "../lib/exporterClient";
import type { Connection, Setup } from "../lib/exporterClient";
import { applyEvent, isDirty, useExporterStore, type Run } from "./exporterStore";

const m = vi.mocked(client);
const conn = (server: string): Connection => ({ server, database: "d", auth: "sql", trustServerCertificate: false });
const setup = (name: string, server: string, unticked: string[] = []): Setup => ({
  name,
  source: conn(server),
  destination: conn("localhost"),
  unticked,
});
const table = (name: string) => ({ schema: "dbo", name, rowCount: 1, rowByRow: null });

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

it("unlock opens the setup saved last, with its own ticks", async () => {
  const [first, second] = [setup("No audit", "a", ["dbo.A"]), setup("Full", "a")];
  m.unlockSetups.mockResolvedValue([first, second]);
  m.listTables.mockResolvedValue([table("A")]);
  await useExporterStore.getState().unlock("pw");
  const s = useExporterStore.getState();
  expect([s.setup, s.source, s.destination, s.lock]).toEqual(["No audit", first.source, first.destination, "unlocked"]);
  expect(m.listTables).toHaveBeenCalledWith(first.source);
  expect([...s.unticked]).toEqual(["dbo.A"]);
  expect(s.tablesFor).toBe(first.source);
  expect(isDirty(s)).toBe(false);
  await s.openSetup("Full");
  expect([...useExporterStore.getState().unticked]).toEqual([]);
  expect(m.loadUnticked).not.toHaveBeenCalled();
});

it("unlock stays unlocked and shows a table load failure", async () => {
  m.unlockSetups.mockResolvedValue([setup("S", "a")]);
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

it("refresh copies the ticked tables and saves nothing", async () => {
  useExporterStore.setState({ tables: [table("A"), table("B")], unticked: new Set(["dbo.B"]), ...loaded() });
  m.startRefresh.mockResolvedValue({ skipped: [], tablesCopied: 1, rowsCopied: 1, tablesSkipped: [], tablesRowByRow: [], tables: [], copyMillis: 0 });
  await useExporterStore.getState().refresh();
  const s = useExporterStore.getState();
  expect(m.startRefresh).toHaveBeenCalledWith(s.source, s.destination, ["dbo.A"]);
  expect(s.run.status).toBe("done");
  expect(m.saveUnticked).not.toHaveBeenCalled();
  expect(m.saveSetups).not.toHaveBeenCalled();
});

it("a setup saved before a failed refresh comes back after a restart", async () => {
  let file: Setup[] = [];
  m.saveSetups.mockImplementation(async (setups) => void (file = JSON.parse(JSON.stringify(setups))));
  m.unlockSetups.mockImplementation(async () => file);
  m.listTables.mockResolvedValue([table("A"), table("Log")]);
  m.loadUnticked.mockResolvedValue([]);
  m.startRefresh.mockRejectedValue({ kind: "internal", message: "x" });
  const store = useExporterStore.getState();
  store.setSource(conn("test"));
  store.setDestination(conn("localhost"));
  await store.loadTables();
  store.toggle("dbo.Log");
  await store.saveSetup("Orders");
  await store.refresh();
  expect(useExporterStore.getState().run.status).toBe("failed");

  useExporterStore.setState(useExporterStore.getInitialState(), true);
  await useExporterStore.getState().unlock("pw");
  const s = useExporterStore.getState();
  expect([s.setup, s.source, s.destination]).toEqual(["Orders", conn("test"), conn("localhost")]);
  expect([...s.unticked]).toEqual(["dbo.Log"]);
});

it("the first save asks for a password, then finishes under the same name", async () => {
  m.loadUnticked.mockResolvedValue([]);
  m.saveSetups.mockRejectedValueOnce({ kind: "password_required" });
  const store = useExporterStore.getState();
  store.setSource(conn("a"));
  await store.saveSetup("S");
  expect(useExporterStore.getState()).toMatchObject({ pendingSave: "S", setup: null, setups: [] });
  await store.saveSetup("S", "pw");
  expect(m.saveSetups).toHaveBeenLastCalledWith([expect.objectContaining({ name: "S" })], "pw");
  expect(useExporterStore.getState()).toMatchObject({ pendingSave: null, setup: "S", lock: "unlocked" });
});

const open = async (...setups: Setup[]) => {
  m.unlockSetups.mockResolvedValue(setups);
  await useExporterStore.getState().unlock("pw");
};

it("saving while the server is unreachable keeps the setup's ticks and the other setups", async () => {
  m.listTables.mockRejectedValue({ kind: "connection", message: "refused" });
  const other = setup("Other", "b", ["dbo.X"]);
  await open(setup("S", "a", ["dbo.Log"]), other);
  useExporterStore.getState().setDestination(conn("new"));
  await useExporterStore.getState().saveSetup("S");
  expect(m.saveSetups).toHaveBeenCalledWith([{ ...setup("S", "a", ["dbo.Log"]), destination: conn("new") }, other], undefined);
  expect(m.saveUnticked).toHaveBeenCalledWith(conn("a"), ["dbo.Log"]);
});

it("a failed save changes nothing in memory", async () => {
  m.listTables.mockResolvedValue([]);
  await open(setup("S", "a"));
  const before = useExporterStore.getState().setups;
  m.saveSetups.mockRejectedValue({ kind: "internal", message: "disk full" });
  await expect(useExporterStore.getState().saveSetup("T")).rejects.toMatchObject({ message: "disk full" });
  await expect(useExporterStore.getState().deleteSetup()).rejects.toMatchObject({ message: "disk full" });
  expect(useExporterStore.getState()).toMatchObject({ setups: before, setup: "S" });
});

it("delete removes only the open setup and shows a blank one", async () => {
  m.listTables.mockResolvedValue([]);
  await open(setup("S", "a"), setup("T", "b"));
  await useExporterStore.getState().deleteSetup();
  expect(m.saveSetups).toHaveBeenCalledWith([setup("T", "b")]);
  const s = useExporterStore.getState();
  expect([s.setup, s.source.server, isDirty(s)]).toEqual([null, "", false]);
});

it("retesting a connection keeps unsaved ticks", async () => {
  m.listTables.mockResolvedValue([table("A")]);
  await open(setup("S", "a"));
  useExporterStore.getState().toggle("dbo.A");
  useExporterStore.getState().setSource({ ...conn("a"), username: "u" });
  await useExporterStore.getState().loadTables();
  expect([...useExporterStore.getState().unticked]).toEqual(["dbo.A"]);
});

it("going to another database and back restores the open setup's ticks", async () => {
  m.listTables.mockResolvedValue([table("A")]);
  m.loadUnticked.mockResolvedValue([]);
  await open(setup("S", "a", ["dbo.A"]));
  for (const server of ["b", "a"]) {
    useExporterStore.getState().setSource(conn(server));
    await useExporterStore.getState().loadTables();
  }
  expect([...useExporterStore.getState().unticked]).toEqual(["dbo.A"]);
  expect(isDirty(useExporterStore.getState())).toBe(false);
});

it("isDirty sees connection and tick edits, not tables that are gone or an empty username", async () => {
  m.listTables.mockResolvedValue([table("A")]);
  await open(setup("S", "a", ["DBO.a", "dbo.Gone"]));
  const dirty = () => isDirty(useExporterStore.getState());
  expect(dirty()).toBe(false);
  useExporterStore.getState().setSource({ ...conn("a"), username: "" });
  expect(dirty()).toBe(false);
  useExporterStore.getState().toggle("dbo.A");
  expect(dirty()).toBe(true);
  useExporterStore.getState().toggle("dbo.A");
  useExporterStore.getState().setDestination(conn("x"));
  expect(dirty()).toBe(true);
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
    emit({ kind: "dataStarted", tables: 2, rows: 30000 });
    emit({ kind: "tableStarted", table: "dbo.A", rowCount: 30000, rowByRow: false });
    emit({ kind: "tableRows", table: "dbo.A", rows: 10000 });
    emit({ kind: "tableRows", table: "dbo.A", rows: 20000 });
    return { skipped: [], tablesCopied: 0, rowsCopied: 0, tablesSkipped: [], tablesRowByRow: [], tables: [], copyMillis: 0 };
  });
  await useExporterStore.getState().refresh();
  const run = useExporterStore.getState().run;
  expect(run.step).toBe("data");
  expect(run.schema).toEqual({ done: 1, total: 2 });
  expect(run.data).toEqual({ done: 0, total: 2, rows: 0, rowCount: 30000 });
  expect(run.copying).toEqual([{ name: "dbo.A", rows: 20000, rowCount: 30000, rowByRow: false }]);
  expect(unlisten).toHaveBeenCalled();
});

it("tables copied at once keep their place; a deferred one isn't counted until it finishes", () => {
  const start = (table: string, rowByRow = false): client.RefreshEvent => ({ kind: "tableStarted", table, rowCount: 10, rowByRow });
  const fold = (run: Run, ...events: client.RefreshEvent[]) => events.reduce(applyEvent, run);
  const names = (run: Run) => run.copying?.map((t) => t?.name ?? null);

  let run = fold({ status: "running" }, { kind: "dataStarted", tables: 4, rows: 40 }, start("A"), start("B"), start("C"));
  run = fold(run, { kind: "tableRows", table: "B", rows: 7 }, { kind: "tableFinished", table: "A", rows: 11 }, start("D"));
  expect(names(run)).toEqual(["D", "B", "C"]);
  expect(run.copying?.[1]?.rows).toBe(7);
  expect(run.data).toMatchObject({ done: 1, rows: 11 });

  run = fold(run, { kind: "tableDeferred", table: "B" }, { kind: "tableFinished", table: "C", rows: 10 }, { kind: "tableFinished", table: "D", rows: 10 });
  expect(names(run)).toEqual([null, null, null]);
  expect(run.data).toMatchObject({ done: 3, rows: 31 });

  run = fold(run, start("B", true), { kind: "tableFinished", table: "B", rows: 10 });
  expect(run.copying).toEqual([null, null, null]);
  expect(run.data).toMatchObject({ done: 4, rows: 41 });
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
