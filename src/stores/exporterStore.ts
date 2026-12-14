import { create } from "zustand";
import * as client from "../lib/exporterClient";
import type { Connection, RefreshEvent, RunSummary, Step, TableInfo } from "../lib/exporterClient";
import { toAppError, type AppError } from "../lib/ipc";

export interface Run {
  status: "idle" | "running" | "done" | "failed";
  step?: Step;
  schema?: { done: number; total: number };
  table?: { name: string; index: number; total: number; rowCount: number; rows: number };
  summary?: RunSummary;
  error?: AppError;
  /** Undefined until the run's first event; null when the log file could not be created. */
  log?: string | null;
}

/** Folds one progress event into the run, so progress state stays the same size however long the run. */
export function applyEvent(run: Run, e: RefreshEvent): Run {
  switch (e.kind) {
    case "step":
      return { ...run, step: e.step };
    case "schemaProgress":
      return { ...run, schema: { done: e.done, total: e.total } };
    case "tableStarted":
      return { ...run, table: { name: e.table, index: e.index, total: e.total, rowCount: e.rowCount, rows: 0 } };
    case "tableRows":
      return run.table?.name === e.table ? { ...run, table: { ...run.table, rows: e.rows } } : run;
    case "logFile":
      return { ...run, log: e.path };
    default:
      return run;
  }
}

const defaultSource = (): Connection => ({ server: "", database: "", auth: "sql", trustServerCertificate: false });
const defaultDestination = (): Connection => ({
  server: "localhost",
  database: "",
  auth: "windows",
  trustServerCertificate: true,
});
const idle = (): Run => ({ status: "idle" });

interface State {
  sqlpackage: "checking" | "found" | "missing";
  lock: "unknown" | "locked" | "unlocked" | "none";
  source: Connection;
  destination: Connection;
  tables: TableInfo[];
  /** The source object `tables` was loaded for; any edit replaces `source`, so a stale list never matches. */
  tablesFor: Connection | null;
  tablesError?: AppError;
  unticked: Set<string>;
  run: Run;
  needsPassword: boolean;
  startupError?: AppError;
  startup(): Promise<void>;
  unlock(password: string): Promise<void>;
  startFresh(): Promise<void>;
  setSource(c: Connection): void;
  setDestination(c: Connection): void;
  loadTables(): Promise<void>;
  toggle(key: string): void;
  setAll(ticked: boolean): void;
  refresh(): Promise<void>;
  savePassword(password: string): Promise<void>;
  clearNeedsPassword(): void;
}

const keyOf = (t: TableInfo) => `${t.schema}.${t.name}`;

export const useExporterStore = create<State>((set, get) => ({
  sqlpackage: "checking",
  lock: "unknown",
  source: defaultSource(),
  destination: defaultDestination(),
  tables: [],
  tablesFor: null,
  unticked: new Set(),
  run: idle(),
  needsPassword: false,

  async startup() {
    set({ startupError: undefined });
    try {
      const [path, exists] = await Promise.all([client.checkSqlpackage(), client.connectionsExist()]);
      // Lock is only decided once, so re-checking never re-locks an unlocked session.
      set((s) => ({
        sqlpackage: path ? "found" : "missing",
        lock: s.lock === "unknown" ? (exists ? "locked" : "none") : s.lock,
      }));
    } catch (e) {
      set({ startupError: toAppError(e) });
    }
  },

  async unlock(password) {
    const c = await client.unlockConnections(password);
    set({ source: c.source, destination: c.destination, lock: "unlocked" });
    await get().loadTables();
  },

  async startFresh() {
    await client.resetConnections();
    set({ lock: "none", source: defaultSource(), destination: defaultDestination() });
  },

  setSource: (source) => set({ source, tablesError: undefined }),
  setDestination: (destination) => set({ destination }),

  async loadTables() {
    const { source } = get();
    set({ tablesError: undefined });
    try {
      const [tables, saved] = await Promise.all([client.listTables(source), client.loadUnticked(source)]);
      if (get().source !== source) return; // edited while loading
      const savedLower = new Set(saved.map((s) => s.toLowerCase()));
      const unticked = new Set(tables.map(keyOf).filter((k) => savedLower.has(k.toLowerCase())));
      set({ tables, unticked, tablesFor: source });
    } catch (e) {
      if (get().source === source) set({ tablesError: toAppError(e) });
    }
  },

  toggle(key) {
    const unticked = new Set(get().unticked);
    if (!unticked.delete(key)) unticked.add(key);
    set({ unticked });
  },

  setAll: (ticked) => set({ unticked: ticked ? new Set() : new Set(get().tables.map(keyOf)) }),

  async refresh() {
    const { source, destination, tables, tablesFor, unticked } = get();
    // Without the list for this source the run would copy nothing and overwrite the saved selection.
    if (tablesFor !== source) return;
    set({ run: { status: "running" }, needsPassword: false });
    let unlisten: (() => void) | undefined;
    try {
      unlisten = await client.onRefreshProgress((e) => set((s) => ({ run: applyEvent(s.run, e) })));
      const summary = await client.startRefresh(
        source,
        destination,
        tables.map(keyOf).filter((k) => !unticked.has(k)),
      );
      set((s) => ({ run: { ...s.run, status: "done", summary } }));
    } catch (e) {
      set((s) => ({ run: { ...s.run, status: "failed", error: toAppError(e) } }));
      return;
    } finally {
      unlisten?.();
    }
    try {
      await client.saveUnticked(source, [...unticked]);
      await client.saveConnections({ source, destination });
    } catch (e) {
      const error = toAppError(e);
      if (error.kind === "password_required") set({ needsPassword: true });
      else set((s) => ({ run: { ...s.run, error } }));
    }
  },

  async savePassword(password) {
    const { source, destination } = get();
    await client.saveConnections({ source, destination }, password);
    set({ needsPassword: false, lock: "unlocked" });
  },

  clearNeedsPassword: () => set({ needsPassword: false }),
}));
