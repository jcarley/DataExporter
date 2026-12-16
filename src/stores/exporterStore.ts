import { create } from "zustand";
import * as client from "../lib/exporterClient";
import type { Connection, RefreshEvent, RunSummary, Setup, Step, TableInfo } from "../lib/exporterClient";
import { toAppError, type AppError } from "../lib/ipc";

export interface TableCopy {
  name: string;
  rows: number;
  /** Approximate, so `rows` can end above it. */
  rowCount: number;
  rowByRow: boolean;
}

export interface Run {
  status: "idle" | "running" | "done" | "failed";
  step?: Step;
  schema?: { done: number; total: number };
  /** `done` and `rows` count finished tables only. */
  data?: { done: number; total: number; rows: number; rowCount: number };
  /** Tables being copied now. A finished one leaves a null for the next to fill, so the others keep their place. */
  copying?: (TableCopy | null)[];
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
    case "dataStarted":
      return { ...run, data: { done: 0, total: e.tables, rows: 0, rowCount: e.rows }, copying: [] };
    case "tableStarted": {
      const copying = [...(run.copying ?? [])];
      const free = copying.indexOf(null);
      copying[free < 0 ? copying.length : free] = { name: e.table, rows: 0, rowCount: e.rowCount, rowByRow: e.rowByRow };
      return { ...run, copying };
    }
    case "tableRows":
      return { ...run, copying: run.copying?.map((t) => (t?.name === e.table ? { ...t, rows: e.rows } : t)) };
    case "tableFinished":
      return {
        ...run,
        data: run.data && { ...run.data, done: run.data.done + 1, rows: run.data.rows + e.rows },
        copying: run.copying?.map((t) => (t?.name === e.table ? null : t)),
      };
    case "tableDeferred":
      return { ...run, copying: run.copying?.map((t) => (t?.name === e.table ? null : t)) };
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
  /** The database `unticked` belongs to (see `databaseKey`), so retesting a connection keeps the ticks. */
  untickedFor: string | null;
  run: Run;
  /** Saved setups, most recently saved first. */
  setups: Setup[];
  /** Name of the open setup; null for one not saved yet. */
  setup: string | null;
  /** Goes up each time a setup is opened. */
  opened: number;
  /** The name being saved while the user chooses the first password. */
  pendingSave: string | null;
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
  /** Opens a saved setup, or a blank one for null. */
  openSetup(name: string | null): Promise<void>;
  /** Saves what is on screen as `name`; without a known password it sets `pendingSave` instead. */
  saveSetup(name: string, password?: string): Promise<void>;
  deleteSetup(): Promise<void>;
  cancelPendingSave(): void;
}

const keyOf = (t: TableInfo) => `${t.schema}.${t.name}`;
/** Matches `selection_key` in `src-tauri/src/settings.rs`. */
const databaseKey = (c: Connection) => `${c.server}/${c.database}`.toLowerCase();

const sameConnection = (a: Connection, b: Connection) =>
  a.server === b.server &&
  a.database === b.database &&
  a.auth === b.auth &&
  (a.username ?? "") === (b.username ?? "") &&
  (a.password ?? "") === (b.password ?? "") &&
  a.trustServerCertificate === b.trustServerCertificate;

/** Whether the screen differs from the open setup, or from a blank one. */
export function isDirty(s: State): boolean {
  const saved = s.setups.find((x) => x.name === s.setup);
  if (!sameConnection(s.source, saved?.source ?? defaultSource())) return true;
  if (!sameConnection(s.destination, saved?.destination ?? defaultDestination())) return true;
  // Ticks on screen for another database aren't this setup's. Saved names that no longer exist don't count.
  if (!saved || s.untickedFor !== databaseKey(s.source)) return false;
  const names = new Set(saved.unticked.map((k) => k.toLowerCase()));
  return s.tables.map(keyOf).some((k) => names.has(k.toLowerCase()) !== s.unticked.has(k));
}

/** The ticks on screen if they belong to the source's database, else the open setup's, else the last saved for it. */
async function ticksFor(s: State, source: Connection): Promise<string[]> {
  const key = databaseKey(source);
  if (s.untickedFor === key) return [...s.unticked];
  const saved = s.setups.find((x) => x.name === s.setup);
  return saved && databaseKey(saved.source) === key ? saved.unticked : client.loadUnticked(source);
}

export const useExporterStore = create<State>((set, get) => ({
  sqlpackage: "checking",
  lock: "unknown",
  source: defaultSource(),
  destination: defaultDestination(),
  tables: [],
  tablesFor: null,
  unticked: new Set(),
  untickedFor: null,
  run: idle(),
  setups: [],
  setup: null,
  opened: 0,
  pendingSave: null,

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
    const setups = await client.unlockSetups(password);
    set({ setups, lock: "unlocked" });
    await get().openSetup(setups[0]?.name ?? null);
  },

  async startFresh() {
    await client.resetConnections();
    set({ lock: "none", setups: [] });
    await get().openSetup(null);
  },

  setSource: (source) => set({ source, tablesError: undefined }),
  setDestination: (destination) => set({ destination }),

  async loadTables() {
    const { source } = get();
    const key = databaseKey(source);
    set({ tablesError: undefined });
    try {
      const [tables, saved] = await Promise.all([client.listTables(source), ticksFor(get(), source)]);
      if (get().source !== source) return; // edited while loading
      const known = get().untickedFor === key ? [...get().unticked] : saved;
      const savedLower = new Set(known.map((s) => s.toLowerCase()));
      const unticked = new Set(tables.map(keyOf).filter((k) => savedLower.has(k.toLowerCase())));
      set({ tables, unticked, untickedFor: key, tablesFor: source });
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
    // Without the list for this source the run would copy nothing.
    if (tablesFor !== source) return;
    set({ run: { status: "running" } });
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
    } finally {
      unlisten?.();
    }
  },

  async openSetup(name) {
    const saved = get().setups.find((s) => s.name === name);
    set((s) => ({
      setup: saved?.name ?? null,
      opened: s.opened + 1,
      source: saved?.source ?? defaultSource(),
      destination: saved?.destination ?? defaultDestination(),
      tables: [],
      tablesFor: null,
      tablesError: undefined,
      unticked: new Set(saved?.unticked),
      untickedFor: saved ? databaseKey(saved.source) : null,
    }));
    if (saved) await get().loadTables();
  },

  async saveSetup(name, password) {
    const { source, destination, setups } = get();
    const ticks = await ticksFor(get(), source);
    const next = [{ name, source, destination, unticked: ticks }, ...setups.filter((s) => s.name !== name)];
    // First, so a failure here means nothing was saved, as the error says.
    await client.saveUnticked(source, ticks);
    try {
      await client.saveSetups(next, password);
    } catch (e) {
      if (toAppError(e).kind !== "password_required") throw e;
      set({ pendingSave: name });
      return;
    }
    set({ setups: next, setup: name, pendingSave: null, lock: "unlocked" });
  },

  async deleteSetup() {
    const next = get().setups.filter((s) => s.name !== get().setup);
    await client.saveSetups(next);
    set({ setups: next });
    await get().openSetup(null);
  },

  cancelPendingSave: () => set({ pendingSave: null }),
}));
