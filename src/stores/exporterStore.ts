import { create } from "zustand";
import * as client from "../lib/exporterClient";
import type { Connection, RefreshEvent, RunSummary, TableInfo } from "../lib/exporterClient";
import { toAppError, type AppError } from "../lib/ipc";

export interface Run {
  status: "idle" | "running" | "done" | "failed";
  events: RefreshEvent[];
  summary?: RunSummary;
  error?: AppError;
}

const defaultSource = (): Connection => ({ server: "", database: "", auth: "sql", trustServerCertificate: false });
const defaultDestination = (): Connection => ({
  server: "localhost",
  database: "",
  auth: "windows",
  trustServerCertificate: true,
});
const idle = (): Run => ({ status: "idle", events: [] });

interface State {
  sqlpackage: "checking" | "found" | "missing";
  lock: "unknown" | "locked" | "unlocked" | "none";
  source: Connection;
  destination: Connection;
  tables: TableInfo[];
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
  },

  async startFresh() {
    await client.resetConnections();
    set({ lock: "none", source: defaultSource(), destination: defaultDestination() });
  },

  setSource: (source) => set({ source }),
  setDestination: (destination) => set({ destination }),

  async loadTables() {
    const { source } = get();
    const [tables, saved] = await Promise.all([client.listTables(source), client.loadUnticked(source)]);
    const savedLower = new Set(saved.map((s) => s.toLowerCase()));
    const unticked = new Set(tables.map(keyOf).filter((k) => savedLower.has(k.toLowerCase())));
    set({ tables, unticked });
  },

  toggle(key) {
    const unticked = new Set(get().unticked);
    if (!unticked.delete(key)) unticked.add(key);
    set({ unticked });
  },

  setAll: (ticked) => set({ unticked: ticked ? new Set() : new Set(get().tables.map(keyOf)) }),

  async refresh() {
    const { source, destination, tables, unticked } = get();
    set({ run: { status: "running", events: [] }, needsPassword: false });
    let unlisten: (() => void) | undefined;
    try {
      unlisten = await client.onRefreshProgress((e) =>
        set((s) => ({ run: { ...s.run, events: [...s.run.events, e] } })),
      );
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
