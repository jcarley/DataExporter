// One typed function per Rust command; components and stores import this, never Tauri.
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { call } from "./ipc";

export type Auth = "sql" | "windows";

export interface Connection {
  server: string;
  database: string;
  auth: Auth;
  username?: string | null;
  password?: string | null;
  trustServerCertificate: boolean;
}

export interface Setup {
  name: string;
  source: Connection;
  destination: Connection;
  /** `schema.table` of each table whose data is not copied. */
  unticked: string[];
}

export interface TableInfo {
  schema: string;
  name: string;
  rowCount: number;
  /** Copied with slow inserts: "always" for an xml or image column, "maybe" when it could hold a value over 64 KB. */
  rowByRow: "always" | "maybe" | null;
}

export type Step = "extract" | "drop" | "schema" | "data" | "sequences" | "cleanup";

export type RefreshEvent =
  | { kind: "step"; step: Step }
  | { kind: "schemaProgress"; done: number; total: number }
  | { kind: "dataStarted"; tables: number; rows: number }
  | { kind: "tableStarted"; table: string; rowCount: number; rowByRow: boolean }
  | { kind: "tableRows"; table: string; rows: number }
  | { kind: "tableFinished"; table: string; rows: number }
  /** A value was too large for bulk copy; the table starts again later, row by row. */
  | { kind: "tableDeferred"; table: string }
  | { kind: "logFile"; path: string | null };

export interface SkippedObject {
  object: string;
  error: string;
}

export interface CopiedTable {
  table: string;
  rows: number;
  /** What the rows take up in the destination, without nonclustered indexes. */
  bytes: number;
  millis: number;
}

export interface RunSummary {
  skipped: SkippedObject[];
  tablesCopied: number;
  rowsCopied: number;
  tablesSkipped: string[];
  tablesRowByRow: string[];
  tables: CopiedTable[];
  /** Less than the tables' sum, as several copy at once. */
  copyMillis: number;
}

export const checkSqlpackage = () => call<string | null>("check_sqlpackage");
export const connectionsExist = () => call<boolean>("connections_exist");
export const unlockSetups = (password: string) => call<Setup[]>("unlock_setups", { password });
/** Replaces every saved setup with these. */
export const saveSetups = (setups: Setup[], password?: string) =>
  call<void>("save_setups", { setups, password });
export const resetConnections = () => call<void>("reset_connections");
export const loadUnticked = (source: Connection) => call<string[]>("load_unticked", { source });
export const saveUnticked = (source: Connection, unticked: string[]) =>
  call<void>("save_unticked", { source, unticked });
export const testConnection = (connection: Connection) =>
  call<void>("test_connection", { connection });
export const listTables = (connection: Connection) =>
  call<TableInfo[]>("list_tables", { connection });
export const checkDestination = (source: Connection, destination: Connection) =>
  call<void>("check_destination", { source, destination });
export const startRefresh = (source: Connection, destination: Connection, tables: string[]) =>
  call<RunSummary>("start_refresh", { source, destination, tables });

export const onRefreshProgress = (cb: (e: RefreshEvent) => void): Promise<UnlistenFn> =>
  listen<RefreshEvent>("refresh-progress", (e) => cb(e.payload));

export const openSqlpackageDownload = () =>
  openUrl("https://learn.microsoft.com/sql/tools/sqlpackage/sqlpackage-download");

export const revealLog = (path: string) => revealItemInDir(path);

export type LogOutcome = "succeeded" | "failed" | "unfinished";

export interface LogEntry {
  name: string;
  outcome: LogOutcome;
}

export const listLogs = () => call<LogEntry[]>("list_logs");
export const readLog = (name: string) => call<string>("read_log", { name });
export const deleteLog = (name: string) => call<void>("delete_log", { name });
export const openLogsFolder = () => call<void>("open_logs_folder");
export const copyText = (text: string) => navigator.clipboard.writeText(text);
