# Local Refresh Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Tauri desktop app that rebuilds a local SQL Server database from a test server, covering the full schema with objects that can't be created skipped and listed, plus data for the selected tables, and that remembers connections (encrypted) and table selections (plain).

**Architecture:** Rust backend in `src-tauri/src/` split into focused modules. `sqlpackage` extracts a schema-only dacpac and scripts it against an empty local database. The app runs that script batch by batch over `tiberius`, skipping failures, then bulk-copies selected tables over `tiberius`. Progress goes to the frontend as Tauri events. The React frontend is one page in the Clean slate shell; all IPC goes through `src/lib/`.

**Tech Stack:** Tauri 2, Rust 2024, `tiberius` 0.12 + `tokio`, `age` 0.11 (passphrase), React 19, TypeScript, Vite, Zustand, Flowbite React, Tailwind v4, lucide-react, Vitest + Testing Library. Docker SQL Server 2022 for integration tests.

**Spec:** `docs/superpowers/specs/2026-12-14-local-refresh-design.md`

## Global Constraints

- Shipped target: Windows laptops, local SQL Server 2022 Developer, native install. The app must also build and run on macOS for development (SQL auth only there).
- Source: SQL Server 2022 or newer. Auth options for both connections: SQL login and Windows integrated.
- Settings folder: `<home>/.dataexporter/`. Files: `connections.enc` (age passphrase-encrypted JSON) and `selections.json` (plain). Both are written only after a successful refresh.
- Passwords never in plain text on disk, in logs, or in error messages (scrub them from captured `sqlpackage` output and connection errors).
- A refresh never drops a database unless it passes the local-only guard **and** the user has typed the destination database name.
- Data streams row by row; never buffer a whole table.
- Users, logins, roles, role membership and permissions are excluded from the schema.
- Frontend follows `CLAUDE.md`: Clean slate tokens only in `src/index.css`, no `style` attributes, strict CSP, one `PageHeader` per page, `invoke` only in `src/lib/ipc.ts`.
- No cancel in v1 (builder decision recorded here).

## Review Focus

1. **Passwords with `;`, `'`, `"`, `{`, `}` or `=`** must still connect, both in `tiberius` and in the connection string passed to `sqlpackage`. Test in Task 2 (`ado_string_quotes_special_password`).
2. **Schema or table names with spaces, dots or `]`** (`[dbo].[Order Lines]`, `[a]]b]`) must be bracket-quoted correctly everywhere SQL is built. Test in Task 2 (`quote_ident_escapes_bracket`).
3. **Script batch separators:** `GO` in any case, with surrounding whitespace or a trailing count (`go`, `  GO  `, `GO 2`) splits; `GO` inside a line of SQL or a string does not. Test in Task 5 (`split_handles_go_variants`).
4. **Saved selections whose case differs from the live table** (`dbo.customer` saved, `dbo.Customer` live) still apply, because SQL Server names are case-insensitive by default. Test in Task 3 (`applicable_unticked_is_case_insensitive`).
5. **First run, when the destination database doesn't exist yet,** must skip the drop and succeed. Test in Task 8 (`refresh_into_missing_database`).

---

## File Structure

```
src-tauri/src/
  lib.rs           run(): plugins, managed state, command registration (modified)
  error.rs         AppError, serialized to the frontend as { kind, ... }
  model.rs         Connection, Auth, Connections, TableInfo, TableName, quote_ident, ado_string
  guard.rs         is_local_server, check_destination
  settings.rs      connections.enc (age), selections.json, applicable_unticked
  sqlpackage.rs    locate sqlpackage, run Extract / Script, scrub output
  script.rs        split a SQLCMD deploy script into named batches
  db.rs            connect, test_connection, list_tables
  refresh.rs       the refresh pipeline + RefreshEvent + RunSummary
  commands.rs      #[tauri::command] wrappers and session state
src-tauri/tests/
  integration.rs   #[ignore] tests against the Docker servers
docker/
  compose.yml      two SQL Server 2022 containers
  seed.sql         source database with the risky cases
  README.md        how to start, seed and run integration tests
src/
  index.css, main.tsx, App.tsx (modified)
  theme/flowbiteTheme.ts
  layouts/AppLayout.tsx
  navigation/navItems.ts
  components/PageHeader.tsx, ConnectionCard.tsx, TableList.tsx, RunPanel.tsx
  components/dialogs/SqlpackageDialog.tsx, UnlockDialog.tsx, ConfirmDropDialog.tsx, SetPasswordDialog.tsx
  pages/RefreshPage.tsx
  lib/ipc.ts, lib/exporterClient.ts
  stores/exporterStore.ts
  test/setup.ts
docs/windows-checklist.md
```

---

### Task 1: Git, frontend toolchain and app shell

**Files:**
- Modify: `package.json`, `vite.config.ts`, `src/main.tsx`, `src/App.tsx`, `src-tauri/tauri.conf.json`, `.gitignore`
- Create: `vitest.config.ts`, `src/index.css`, `src/test/setup.ts`, `src/theme/flowbiteTheme.ts`, `.flowbite-react/config.json`, `src/layouts/AppLayout.tsx`, `src/navigation/navItems.ts`, `src/components/PageHeader.tsx`, `src/pages/RefreshPage.tsx`
- Delete: `src/App.css`, `src/assets/` (template only)
- Test: `src/layouts/AppLayout.test.tsx`, `src/components/PageHeader.test.tsx`

**Interfaces:**
- Produces: `<PageHeader title description actions? />`, which renders the only `h1` and focuses it on mount; `<AppLayout />` renders `header`, `nav`, `main` (with an `Outlet`); `navItems: { label: string; to: string; icon: LucideIcon }[]` with one entry `{ label: "Refresh", to: "/" }`; `RefreshPage` stub rendering `PageHeader title="Refresh local database" description="Rebuild your local database from the test server."`.

- [ ] **Step 1:** `git init`, add `node_modules/`, `dist/`, `src-tauri/target/`, `.flowbite-react/class-list.json`, `.flowbite-react/init.tsx` to `.gitignore`. Commit the scaffold as-is: `git commit -m "chore: initial Tauri scaffold"`.
- [ ] **Step 2:** Add hideaway's dependency set at hideaway's versions (`../hideaway/package.json`): flowbite-react, lucide-react (exact pin `1.86.0`), react-router, zustand, both fontsource packages, tailwind + `@tailwindcss/vite`, vitest, jsdom, Testing Library packages. Add scripts `test: vitest run` and `test:watch: vitest`. Run `npm install`.
- [ ] **Step 3:** Mirror hideaway's wiring: `vite.config.ts` plugins `react(), tailwindcss(), flowbiteReact()`; `vitest.config.ts` and `src/test/setup.ts` copied verbatim; `src/index.css` with the token table from `CLAUDE.md` as `@theme` variables and the Flowbite `--gray-*`/`--primary-*` mapping (pattern from `../hideaway/src/index.css`); `src/theme/flowbiteTheme.ts` adapted from hideaway's; `main.tsx` mounting `ThemeInit`, `ThemeProvider`, `HashRouter`, fonts and `index.css`.
- [ ] **Step 4:** Set `tauri.conf.json` `security.csp` and `security.devCsp` to hideaway's values (`../hideaway/src-tauri/tauri.conf.json`).
- [ ] **Step 5: Write failing tests:**
  - `AppLayout.test.tsx` `renders one banner, nav and main in order`: the order of `getByRole("banner")`, `getByRole("navigation")` and `getByRole("main")` in the DOM matches; the nav contains a link named "Refresh".
  - `PageHeader.test.tsx` `renders the only h1 and takes focus`: `getAllByRole("heading", { level: 1 })` has length 1 and the heading is `document.activeElement`.
- [ ] **Step 6:** Run `npm test`. Expect FAIL (modules missing).
- [ ] **Step 7:** Implement `AppLayout` (CSS grid, 240px sidebar from `navItems`), `PageHeader`, `RefreshPage` stub, and route `/` in `App.tsx`. Delete the template greet code, `App.css` and `assets/`, and the `greet` command from `lib.rs`.
- [ ] **Step 8:** Run `npm test` and `npm run build`. Expect PASS, and the build succeeds.
- [ ] **Step 9:** Commit: `feat: Clean slate shell, toolchain and CSP`.

---

### Task 2: Rust core types, quoting and the local-only guard

**Files:**
- Modify: `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs` (add `mod` lines)
- Create: `src-tauri/src/error.rs`, `src-tauri/src/model.rs`, `src-tauri/src/guard.rs`

**Interfaces:**
- Produces:
  ```rust
  // error.rs: serde(tag = "kind", rename_all = "snake_case")
  pub enum AppError {
      SqlpackageMissing,
      WrongPassword,
      PasswordRequired,
      Connection { message: String },
      DestinationNotLocal,
      DestinationIsSource,
      RefreshFailed { step: String, table: Option<String>, message: String, output: Option<String> },
      Internal { message: String },
  }
  // model.rs: all serde(rename_all = "camelCase")
  pub enum Auth { Sql, Windows }                 // serde "sql" / "windows"
  pub struct Connection { pub server: String, pub database: String, pub auth: Auth,
      pub username: Option<String>, pub password: Option<String>, pub trust_server_certificate: bool }
  pub struct Connections { pub source: Connection, pub destination: Connection }
  pub struct TableInfo { pub schema: String, pub name: String, pub row_count: i64 }
  impl TableInfo { pub fn key(&self) -> String }  // "schema.name"
  pub fn quote_ident(s: &str) -> String            // "[" + s.replace(']', "]]") + "]"
  pub fn ado_string(c: &Connection, database: &str) -> String
  // guard.rs
  pub fn is_local_server(server: &str, machine_name: &str) -> bool
  pub fn check_destination(source: &Connection, dest: &Connection, machine_name: &str) -> Result<(), AppError>
  ```

- [ ] **Step 1:** Add to `Cargo.toml`: `thiserror = "2"`. Write failing unit tests (in each file's `#[cfg(test)] mod tests`):
  - `quote_ident_escapes_bracket`: `quote_ident("a]b") == "[a]]b]"`, `quote_ident("Order Lines") == "[Order Lines]"`.
  - `ado_string_quotes_special_password`: for password `p;a"s'w{o}r=d`, the output contains `Password="p;a""s'w{o}r=d"` (values containing `;`, `"`, `'`, `{`, `}` or `=` are wrapped in `"` with inner `"` doubled); also contains `Server=localhost,14331`, `Database=Db`, `TrustServerCertificate=True`; for `Auth::Windows` contains `Integrated Security=True` and no `User ID`.
  - `is_local_server_accepts_local_forms`: true for `localhost`, `LOCALHOST\SQL2022`, `.`, `(local)`, `127.0.0.1,1433`, `tcp:localhost,14332`, and `MYPC\inst` when `machine_name == "mypc"`; false for `testsql01`, `10.0.0.5`, and `MYPC` when `machine_name == ""`.
  - `check_destination_rejects_same_as_source`: source and dest `localhost,14331` / `Db` (database compared case-insensitively) gives `Err(DestinationIsSource)`; the same server with database `Db2` gives `Ok`.
  - `check_destination_rejects_remote`: dest `testsql01` gives `Err(DestinationNotLocal)`.
- [ ] **Step 2:** `cargo test` (from `src-tauri/`). Expect FAIL.
- [ ] **Step 3:** Implement. `is_local_server`: strip an optional `tcp:` prefix, then cut at the first `\` or `,`, then compare case-insensitively against `localhost`, `.`, `(local)`, `127.0.0.1` and a non-empty `machine_name`. `AppError` implements `Serialize` and `std::error::Error` via `thiserror`. Its `Display` never includes a password.
- [ ] **Step 4:** `cargo test` and `cargo clippy`. Expect PASS with no warnings.
- [ ] **Step 5:** Commit: `feat: connection model, identifier quoting and destination guard`.

---

### Task 3: Settings files

**Files:**
- Modify: `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs`
- Create: `src-tauri/src/settings.rs`

**Interfaces:**
- Consumes: `Connections`, `Connection`, `TableInfo`, `AppError` (Task 2).
- Produces:
  ```rust
  pub fn connections_exists(dir: &Path) -> bool
  pub fn save_connections(dir: &Path, c: &Connections, password: &str) -> Result<(), AppError>
  pub fn load_connections(dir: &Path, password: &str) -> Result<Connections, AppError> // bad password or tampered file -> WrongPassword
  pub fn delete_connections(dir: &Path) -> Result<(), AppError> // missing file is Ok
  pub fn load_unticked(dir: &Path, source: &Connection) -> Result<Vec<String>, AppError> // missing file -> empty
  pub fn save_unticked(dir: &Path, source: &Connection, unticked: &[String]) -> Result<(), AppError>
  pub fn applicable_unticked(saved: &[String], live: &[TableInfo]) -> Vec<String> // returns live-cased keys
  ```
  `selections.json` shape: `{ "<server lowercased>/<database lowercased>": ["schema.table", ...] }`. The files are `dir.join("connections.enc")` and `dir.join("selections.json")`; `dir` is created if missing.

- [ ] **Step 1:** Add `age = "0.11"` and `tempfile = "3"` (dev-dependency). Write failing tests:
  - `connections_round_trip`: save, then load with the same password, returns equal `Connections` (derive `PartialEq`).
  - `wrong_password_is_wrong_password`: load with another password gives `Err(AppError::WrongPassword)`.
  - `file_holds_no_plaintext`: the bytes of `connections.enc` do not contain the source password or the server name.
  - `delete_keeps_selections`: save both files, `delete_connections`; `connections_exists` is false and `load_unticked` still returns the saved list.
  - `selections_keyed_by_source`: saving for `srvA/Db1` and loading for `srvA/Db2` gives empty; loading for `SRVA/db1` gives the list.
  - `applicable_unticked_is_case_insensitive`: saved `["dbo.customer", "dbo.Gone"]`, live `[dbo.Customer, dbo.New]` gives `["dbo.Customer"]`.
- [ ] **Step 2:** `cargo test settings`. Expect FAIL.
- [ ] **Step 3:** Implement with `age::scrypt::Recipient` / `age::scrypt::Identity` and `age::encrypt` / `age::decrypt` on the `serde_json` bytes. Write each file to a temp path in the same folder, then rename it over the original (atomic replace). Map any decrypt error to `WrongPassword`.
- [ ] **Step 4:** `cargo test settings`. Expect PASS. (scrypt makes these slow. If a test takes over 5s, set a lower work factor only under `#[cfg(test)]`.)
- [ ] **Step 5:** Commit: `feat: encrypted connections file and plain selections file`.

---

### Task 4: Locating and running sqlpackage

**Files:**
- Modify: `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs`
- Create: `src-tauri/src/sqlpackage.rs`

**Interfaces:**
- Consumes: `Connection`, `ado_string`, `AppError`.
- Produces:
  ```rust
  pub fn candidates(path_var: Option<&OsStr>, home: Option<&Path>, program_files: Option<&Path>) -> Vec<PathBuf>
  pub fn locate() -> Option<PathBuf>        // first candidate that is_file()
  pub async fn extract(exe: &Path, source: &Connection, dacpac: &Path) -> Result<(), AppError>
  pub async fn script(exe: &Path, dacpac: &Path, dest: &Connection, out_sql: &Path) -> Result<(), AppError>
  pub fn scrub(output: &str, secrets: &[&str]) -> String   // replaces each non-empty secret with "***"
  ```
  The file name is `sqlpackage.exe` on Windows and `sqlpackage` elsewhere. Candidate order: each `PATH` entry, then `<home>/.dotnet/tools/`, then (Windows only) `<program_files>/Microsoft SQL Server/<v>/DAC/bin/` for `v` in `170, 160, 150`.

- [ ] **Step 1:** Add `tokio = { version = "1", features = ["process", "fs", "macros", "rt-multi-thread"] }`. Write failing tests:
  - `candidates_order`: with `PATH` = `a<sep>b` and home `/h`, the first three results are `a/<exe>`, `b/<exe>`, `/h/.dotnet/tools/<exe>`.
  - `scrub_hides_password`: `scrub("Login failed pw=Secr3t;", &["Secr3t", ""]) == "Login failed pw=***;"`.
- [ ] **Step 2:** `cargo test sqlpackage`. Expect FAIL.
- [ ] **Step 3:** Implement. `extract` runs `/Action:Extract /SourceConnectionString:<ado> /TargetFile:<dacpac> /p:ExtractAllTableData=false /p:VerifyExtraction=false /p:ExtractApplicationScopedObjectsOnly=true /p:IgnoreUserLoginMappings=true /p:IgnorePermissions=true`. `script` runs `/Action:Script /SourceFile:<dacpac> /TargetConnectionString:<ado> /OutputPath:<out_sql> /p:AllowIncompatiblePlatform=true /p:CreateNewDatabase=false /p:DropObjectsNotInSource=false /p:IgnorePermissions=true /p:IgnoreUserLoginMappings=true /p:IgnoreRoleMembership=true /p:ExcludeObjectTypes=Users;Logins;RoleMembership;Permissions;DatabaseRoles;ApplicationRoles;Credentials;DatabaseScopedCredentials`. Pass each argument as its own `Command::arg` (no shell). A non-zero exit gives `RefreshFailed { step: "extract" | "script", output: Some(scrub(stdout+stderr, passwords)) }`. Add a comment: `// shortcut: passwords ride on sqlpackage's command line, visible to local processes while it runs; acceptable on a single-user dev laptop.` Before writing the code, verify every property name against Microsoft's sqlpackage Extract/Script docs. If one doesn't exist, drop it and note it in the commit message.
- [ ] **Step 4:** `cargo test sqlpackage`. Expect PASS.
- [ ] **Step 5:** Commit: `feat: locate and run sqlpackage`.

---

### Task 5: Deploy script splitter

**Files:**
- Modify: `src-tauri/src/lib.rs`
- Create: `src-tauri/src/script.rs`, `src-tauri/src/testdata/deploy_sample.sql`

**Interfaces:**
- Produces:
  ```rust
  pub struct Batch { pub sql: String, pub object: Option<String> } // object e.g. "View [dbo].[RemoteCustomers]"
  pub fn split(script: &str) -> Vec<Batch>
  ```
  Rules: lines starting with `:setvar NAME "value"` define variables; other lines starting with `:` (`:on error exit` and the like) are dropped. `$(NAME)` is replaced with its value everywhere. A line that, trimmed and case-insensitive, is `GO` or `GO <n>` ends a batch. Whitespace-only batches are dropped. A batch whose only statement is `PRINT N'Creating <Type> <name>...';` sets `object = Some("<Type> <name>")` on the next non-PRINT batch and is dropped itself.

- [ ] **Step 1:** Write `testdata/deploy_sample.sql`, shaped like real sqlpackage Script output: a `:setvar DatabaseName "Local"` header, `:on error exit`, the `__IsSqlCmdEnabled` check, `USE [$(DatabaseName)];`, then `PRINT N'Creating Table [dbo].[Customer]...';` / `GO` / `CREATE TABLE ...` / `GO`, and a `PRINT` + `CREATE VIEW` pair. Write failing tests:
  - `split_substitutes_variables`: no batch contains `$(`, and one batch contains `USE [Local]`.
  - `split_names_objects`: the batch containing `CREATE TABLE` has `object == Some("Table [dbo].[Customer]")`.
  - `split_handles_go_variants`: input `"A\n  go  \nB\nGO 2\nSELECT 'GO'\nC GO\n"` gives batch SQL `["A", "B", "SELECT 'GO'\nC GO"]` (trimmed).
- [ ] **Step 2:** `cargo test script`. Expect FAIL.
- [ ] **Step 3:** Implement a line-based scan.
- [ ] **Step 4:** `cargo test script`. Expect PASS.
- [ ] **Step 5:** Commit: `feat: split sqlpackage deploy script into named batches`.

---

### Task 6: Docker test servers and seed

**Files:**
- Create: `docker/compose.yml`, `docker/seed.sql`, `docker/README.md`

**Interfaces:**
- Produces: source at `localhost,14331`, destination at `localhost,14332`, both `sa` / `DataExporter#2026` with `TrustServerCertificate`. Source database `SeedDb` containing:
  - `dbo.Customer` (identity PK, 1,000 rows, ids starting at 1000 with gaps), `dbo.[Order Lines]` (FK to Customer, 5,000 rows), `dbo.AuditLog` (FK to Customer, 2,000 rows, unticked in tests);
  - `dbo.Invoice` with a computed column and a `rowversion` column (100 rows);
  - sequence `dbo.InvoiceNo` advanced to 500;
  - trigger `dbo.trg_Customer_Audit` on Customer that inserts into AuditLog;
  - linked server `REMOTE` (loopback to the source instance), view `dbo.RemoteCustomers` selecting from `REMOTE.SeedDb.dbo.Customer`, and view `dbo.RemoteCustomerCount` selecting from `dbo.RemoteCustomers` (a dependent object);
  - procedure `dbo.GetCustomer` and scalar function `dbo.Fullname` that compile locally.

  Integration-test env vars (in `docker/README.md`): `DX_SOURCE=localhost,14331`, `DX_DEST=localhost,14332`, `DX_PASSWORD=DataExporter#2026`.

- [ ] **Step 1:** Write `compose.yml` with two `mcr.microsoft.com/mssql/server:2022-latest` services (`ACCEPT_EULA=Y`, `MSSQL_SA_PASSWORD`, `platform: linux/amd64` for Apple Silicon) and the seed run once against the source via `sqlcmd` in the container.
- [ ] **Step 2:** Write `seed.sql` (idempotent: drop and recreate `SeedDb`).
- [ ] **Step 3:** Run `docker compose -f docker/compose.yml up -d`, then run the seed. Verify with `sqlcmd` that `SELECT COUNT(*) FROM SeedDb.dbo.RemoteCustomers` returns 1000 on the source.
- [ ] **Step 4:** Document start, seed, stop, and the `cargo test -- --ignored` command in `docker/README.md`, plus the one-time `dotnet tool install -g microsoft.sqlpackage` on the Mac.
- [ ] **Step 5:** Commit: `test: docker SQL Server pair with seeded source`.

---

### Task 7: Database access

**Files:**
- Modify: `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs`
- Create: `src-tauri/src/db.rs`, `src-tauri/tests/integration.rs`

**Interfaces:**
- Consumes: `Connection`, `TableInfo`, `AppError`, `scrub`.
- Produces:
  ```rust
  pub type Client = tiberius::Client<tokio_util::compat::Compat<tokio::net::TcpStream>>;
  pub async fn connect(c: &Connection, database: &str) -> Result<Client, AppError>
  pub async fn test_connection(c: &Connection) -> Result<(), AppError>
  pub async fn list_tables(c: &Connection) -> Result<Vec<TableInfo>, AppError> // user tables, ordered by schema, name; row_count from sys.partitions (index_id 0/1)
  ```
  On non-Windows, `Auth::Windows` returns `AppError::Connection { message: "Windows authentication is only available on Windows." }`.

- [ ] **Step 1:** Add `tiberius = "0.12"` (default features), `tokio-util = { version = "0.7", features = ["compat"] }`, `futures-util = "0.3"`. Build `tiberius::Config` field by field (`host`, `port`, `instance_name`, `database`, `authentication`, `trust_cert`), not from an ADO string, so special characters need no escaping. Parse `server` into host, optional `\instance` and optional `,port`. With a named instance, use `Config::instance_name` plus `TcpStream` to the SQL Browser-resolved port (`tiberius::SqlBrowser`).
- [ ] **Step 2:** Write ignored integration tests in `tests/integration.rs` (helper `fn source() -> Connection` reads `DX_*`):
  - `connects_to_source`: `test_connection(&source())` is `Ok`.
  - `bad_password_is_connection_error_without_password`: a wrong password gives `Err(Connection { message })`, and the message doesn't contain the password used.
  - `lists_seed_tables`: `list_tables` includes `dbo.Customer` with `row_count == 1000` and `dbo.Order Lines`.
- [ ] **Step 3:** Run `cargo test --test integration -- --ignored` with Docker up. Expect FAIL, then implement, then PASS.
- [ ] **Step 4:** Commit: `feat: connect, test connection and list tables`.

---

### Task 8: Refresh pipeline

**Files:**
- Modify: `src-tauri/src/lib.rs`, `src-tauri/tests/integration.rs`
- Create: `src-tauri/src/refresh.rs`

**Interfaces:**
- Consumes: everything from Tasks 2–7.
- Produces:
  ```rust
  // serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase"); RunSummary/SkippedObject serde(rename_all = "camelCase")
  pub enum RefreshEvent {
      Step { step: Step },                                   // Step: extract | drop | schema | data | sequences | cleanup
      SchemaProgress { done: usize, total: usize },
      TableStarted { table: String, index: usize, total: usize, row_count: i64 },
      TableRows { table: String, rows: u64 },                // emitted at most every 10,000 rows and at table end
  }
  pub struct SkippedObject { pub object: String, pub error: String }
  pub struct RunSummary { pub skipped: Vec<SkippedObject>, pub tables_copied: usize, pub rows_copied: u64, pub tables_skipped: Vec<String> }
  pub async fn run(exe: &Path, source: &Connection, dest: &Connection, tables: &[String],
                   machine_name: &str, emit: impl Fn(RefreshEvent) + Send + Sync) -> Result<RunSummary, AppError>
  ```
  `tables` are the selected `schema.table` keys.

  Pipeline (failures other than schema batches give `RefreshFailed { step, table, message, output }`; the temp dir is always removed):
  1. `check_destination` (machine name from env `COMPUTERNAME`, else empty).
  2. `extract` to `<tempdir>/schema.dacpac`.
  3. Connect to `master` on dest. If the database exists: `ALTER DATABASE <q> SET SINGLE_USER WITH ROLLBACK IMMEDIATE; DROP DATABASE <q>`. Then `CREATE DATABASE <q>`.
  4. `script` to `<tempdir>/deploy.sql`, `split`, and run each batch on a dest connection to the database. Record failures as `SkippedObject { object: batch.object or the first 80 chars of SQL, error }`. Skip batches that only switch database context (`USE`) or toggle `NOEXEC`.
  5. For each selected table whose `CREATE TABLE` wasn't skipped: `ALTER TABLE <q> NOCHECK CONSTRAINT ALL; DISABLE TRIGGER ALL ON <q>`; column list from `sys.columns` excluding `is_computed = 1` and type `timestamp`; stream `SELECT <cols> FROM <q>` on source into `client.bulk_insert_with_options(<q>, &cols, SqlBulkCopyOptions::KeepIdentity | SqlBulkCopyOptions::KeepNulls | SqlBulkCopyOptions::TableLock, &[])`, converting each `Row` into a `TokenRow`; finalize; then `ALTER TABLE <q> CHECK CONSTRAINT ALL; ENABLE TRIGGER ALL ON <q>`. Selected tables whose create was skipped go in `tables_skipped`. If the installed tiberius has no `bulk_insert_with_options` / `KeepIdentity`, stop and report back instead of substituting row-by-row inserts.
  5a. Before copying any data, check every selected table on the source: system-versioned temporal (`sys.tables.temporal_type = 2`), memory-optimized (`is_memory_optimized = 1`), or a column of type `sql_variant`, `hierarchyid`, `geometry` or `geography`. If any match, fail with `RefreshFailed { step: "data", table: Some(<key>), message: "This kind of table isn't supported yet: <reason>." }` (spec: fail clearly, don't skip silently).
  6. For each source sequence (`sys.sequences`) that exists on dest: `ALTER SEQUENCE <q> RESTART WITH <current_value + increment>`.
  7. Return the summary.

- [ ] **Step 1:** Write ignored integration tests (dest database `SeedLocal`, selected = every seed table except `dbo.AuditLog`):
  - `refresh_into_missing_database`: with `SeedLocal` absent beforehand, `run` is `Ok`.
  - `refresh_copies_data_and_identity`: `dbo.Customer` has 1,000 rows, and its `MIN(Id)` and `MAX(Id)` equal the source's; `dbo.[Order Lines]` has 5,000 rows; `dbo.AuditLog` exists with 0 rows; `dbo.Invoice` has 100 rows, its computed column has values, and every row's `rowversion` column is non-null (rowversion is excluded from the copy and freshly generated by the destination).
  - `refresh_skips_and_lists_linked_server_objects`: `summary.skipped` names `View [dbo].[RemoteCustomers]` and `View [dbo].[RemoteCustomerCount]`; `dbo.GetCustomer` and `dbo.Fullname` exist on dest.
  - `refresh_leaves_constraints_enabled_untrusted`: no FK on dest has `is_disabled = 1`; triggers are enabled.
  - `refresh_restarts_sequence`: `NEXT VALUE FOR dbo.InvoiceNo` on dest is greater than 500.
  - `refresh_twice_replaces_database`: a second `run` is `Ok` and row counts are unchanged.
  - `refresh_rejects_unsupported_table`: create `dbo.Geo (Id int, Shape geography)` on the source and select it, so the run returns `RefreshFailed { step: "data", table: Some("dbo.Geo") }`; drop it afterwards.
  - `refresh_refuses_source_as_dest`: dest equal to source gives `Err(DestinationIsSource)`, and the source database still exists.
- [ ] **Step 2:** Run them and confirm they FAIL.
- [ ] **Step 3:** Implement `run`.
- [ ] **Step 4:** `cargo test --test integration -- --ignored`, then `cargo clippy`. Expect PASS.
- [ ] **Step 5:** Commit: `feat: refresh pipeline with skip-and-list schema and bulk data copy`.

---

### Task 9: Tauri commands

**Files:**
- Modify: `src-tauri/src/lib.rs`
- Create: `src-tauri/src/commands.rs`

**Interfaces:**
- Consumes: Tasks 2–8.
- Produces (command name → args → result; args camelCase on the JS side):
  - `check_sqlpackage` → `()` → `string | null` (path)
  - `connections_exist` → `()` → `bool`
  - `unlock_connections` → `{ password }` → `Connections`; on success the password is kept in session state
  - `save_connections` → `{ connections, password?: string }` → `()`; uses the given password (and stores it in the session), else the session password, else `Err(PasswordRequired)`
  - `reset_connections` → `()` → `()`; deletes `connections.enc` and clears the session password
  - `load_unticked` → `{ source }` → `string[]`
  - `save_unticked` → `{ source, unticked }` → `()`
  - `test_connection` → `{ connection }` → `()`
  - `list_tables` → `{ connection }` → `TableInfo[]`
  - `check_destination` → `{ source, destination }` → `()`
  - `start_refresh` → `{ source, destination, tables }` → `RunSummary`; emits `"refresh-progress"` with `RefreshEvent` payloads
  - Session state: `struct Session { password: Mutex<Option<secrecy::SecretString>> }` via `.manage()`. Settings dir: `app.path().home_dir()?.join(".dataexporter")`.

- [ ] **Step 1:** Write a failing unit test `save_requires_password_first_time` against a plain helper `fn resolve_password(given: Option<String>, session: &Mutex<Option<SecretString>>) -> Result<SecretString, AppError>`: `(None, empty)` gives `PasswordRequired`; `(Some("x"), empty)` gives `x` and stores it; `(None, "x")` gives `x`.
- [ ] **Step 2:** `cargo test commands`. Expect FAIL. Implement. Expect PASS.
- [ ] **Step 3:** Register every command in `generate_handler!` and remove `greet`. Run `cargo build`.
- [ ] **Step 4:** Commit: `feat: expose backend as Tauri commands`.

---

### Task 10: Frontend IPC client and store

**Files:**
- Create: `src/lib/ipc.ts`, `src/lib/exporterClient.ts`, `src/stores/exporterStore.ts`
- Test: `src/lib/exporterClient.test.ts`, `src/stores/exporterStore.test.ts`

**Interfaces:**
- Consumes: Task 9's commands.
- Produces:
  - `ipc.ts`: `call<T>(command, args?)` (the only `invoke` import), `AppError` type mirroring Rust, `toAppError(reason: unknown): AppError` (unknown values become `{ kind: "internal", message: "Unexpected error" }`).
  - `exporterClient.ts`: one typed function per command (`checkSqlpackage`, `connectionsExist`, `unlockConnections`, `saveConnections`, `resetConnections`, `loadUnticked`, `saveUnticked`, `testConnection`, `listTables`, `checkDestination`, `startRefresh`), plus `onRefreshProgress(cb): Promise<UnlistenFn>` wrapping `listen("refresh-progress")`. TS types `Connection`, `Auth`, `Connections`, `TableInfo`, `RefreshEvent`, `RunSummary` mirror Rust's camelCase JSON.
  - `exporterStore.ts` (Zustand), state:
    `sqlpackage: "checking" | "found" | "missing"`, `lock: "unknown" | "locked" | "unlocked" | "none"`, `source: Connection`, `destination: Connection`, `tables: TableInfo[]`, `unticked: Set<string>`, `run: { status: "idle" | "running" | "done" | "failed"; events: RefreshEvent[]; summary?: RunSummary; error?: AppError }`, `needsPassword: boolean`;
    actions: `startup()`, `unlock(password)`, `startFresh()`, `setSource(c)`, `setDestination(c)`, `loadTables()` (calls `listTables` then `loadUnticked`, and sets `unticked` to `saved ∩ live` with a case-insensitive match, keeping live casing), `toggle(key)`, `setAll(ticked: boolean)`, `refresh()` (runs, then on success calls `saveUnticked`, then `saveConnections`; a `password_required` error sets `needsPassword: true`), `savePassword(password)`.
  - Defaults: source `{ server: "", database: "", auth: "sql", trustServerCertificate: false }`, destination `{ server: "localhost", database: "", auth: "windows", trustServerCertificate: true }`.

- [ ] **Step 1:** Write failing tests (mock `@tauri-apps/api/core` in the client test, and mock `exporterClient` in the store test):
  - `startup marks missing sqlpackage`: `checkSqlpackage` resolves `null`, so `sqlpackage === "missing"`.
  - `startup locks when file exists`: `connectionsExist` true gives `lock === "locked"`; false gives `"none"`.
  - `unlock fills connections`: after `unlock("pw")`, `source` and `destination` equal the returned values and `lock === "unlocked"`.
  - `loadTables applies saved unticked case-insensitively`: live `dbo.Customer`, `dbo.New`; saved `["dbo.customer", "dbo.Gone"]` gives `unticked` = `{"dbo.Customer"}`.
  - `refresh saves selections then asks for password`: `startRefresh` resolves, `saveConnections` rejects `{ kind: "password_required" }`; then `saveUnticked` was called with the unticked list, `needsPassword === true` and `run.status === "done"`.
  - `refresh failure keeps settings unsaved`: `startRefresh` rejects `refresh_failed`, so `run.status === "failed"` and `saveUnticked` / `saveConnections` were not called.
  - `client passes camelCase args`: `startRefresh(s, d, ["dbo.A"])` calls `invoke("start_refresh", { source: s, destination: d, tables: ["dbo.A"] })`.
- [ ] **Step 2:** `npm test`. Expect FAIL. Implement. Expect PASS.
- [ ] **Step 3:** Commit: `feat: IPC client and exporter store`.

---

### Task 11: Startup dialogs

**Files:**
- Create: `src/components/dialogs/SqlpackageDialog.tsx`, `src/components/dialogs/UnlockDialog.tsx`
- Modify: `src/pages/RefreshPage.tsx` (calls `startup()` on mount and renders the dialogs)
- Test: `src/components/dialogs/StartupDialogs.test.tsx`

**Interfaces:**
- Consumes: store `sqlpackage`, `lock`, `startup`, `unlock`, `startFresh`.
- Copy (exact):
  - Sqlpackage dialog title `sqlpackage is not installed`; body `DataExporter uses Microsoft's sqlpackage tool to copy the database schema. Install it with one of these options, then select Check again.`; option 1 shows the command `dotnet tool install -g microsoft.sqlpackage` (Geist Mono, copyable); option 2 is the link `Download sqlpackage from Microsoft`, opened with `openUrl("https://learn.microsoft.com/sql/tools/sqlpackage/sqlpackage-download")` from `@tauri-apps/plugin-opener`; button `Check again` re-runs the check. It can't be dismissed while the tool is missing.
  - Unlock dialog title `Unlock saved connections`; password field label `Password`; buttons `Unlock` (primary) and `Start fresh` (outline). A wrong password shows `That password didn't work. Try again.` in danger text with an icon. `Start fresh` asks `Delete your saved connections? Your table selections are kept.` with buttons `Delete connections` (danger) and `Cancel`.

- [ ] **Step 1:** Write failing tests: `shows install dialog when sqlpackage missing` (title visible, `Check again` calls `checkSqlpackage` again); `unlock wrong password shows error` (`unlockConnections` rejects `wrong_password`, so the error text is shown and the dialog stays open); `start fresh confirms then resets` (calls `resetConnections` only after `Delete connections`; the dialog closes and `lock === "none"`).
- [ ] **Step 2:** `npm test`. Expect FAIL. Implement with Flowbite `Modal`, `TextInput` and `Button`. Expect PASS.
- [ ] **Step 3:** Commit: `feat: sqlpackage check and unlock dialogs`.

---

### Task 12: Connection cards and table list

**Files:**
- Create: `src/components/ConnectionCard.tsx`, `src/components/TableList.tsx`
- Modify: `src/pages/RefreshPage.tsx`
- Test: `src/components/ConnectionCard.test.tsx`, `src/components/TableList.test.tsx`

**Interfaces:**
- Consumes: store connection fields, `testConnection`, `loadTables`, `toggle`, `setAll`.
- Produces:
  - `<ConnectionCard title="Source (test)" | "Destination (local)" value onChange />`: fields Server, Database, Authentication (select `SQL Server login` / `Windows`), Username and Password (shown only for SQL login), checkbox `Trust server certificate`, and outline button `Test connection`, which shows `Connected` (success, with icon) or the error message (danger, with icon). On the source card, a successful test triggers `loadTables()`.
  - `<TableList />`: bordered table panel with a search field, `Select all` / `Select none` buttons, a `Table` column (Geist Mono, `schema.name`) and a right-aligned `Rows` column (`toLocaleString()`), one checkbox per row labelled by the table key, and a footer `N of M tables selected`. Search filters by substring, case-insensitive.

- [ ] **Step 1:** Write failing tests: `password fields hidden for windows auth`; `test connection shows error message` (rejected `connection` error, so its message is visible); `search filters rows`; `unticking updates count` (`2 of 3 tables selected`); `select none unticks all`.
- [ ] **Step 2:** `npm test`. Expect FAIL. Implement. Expect PASS.
- [ ] **Step 3:** Commit: `feat: connection cards and table selection`.

---

### Task 13: Refresh run UI

**Files:**
- Create: `src/components/RunPanel.tsx`, `src/components/dialogs/ConfirmDropDialog.tsx`, `src/components/dialogs/SetPasswordDialog.tsx`
- Modify: `src/pages/RefreshPage.tsx`
- Test: `src/components/RunPanel.test.tsx`, `src/components/dialogs/RunDialogs.test.tsx`

**Interfaces:**
- Consumes: store `run`, `refresh`, `needsPassword`, `savePassword`; `checkDestination`, `onRefreshProgress`.
- Behavior and copy:
  - The `PageHeader` primary action is `Refresh local database`, disabled while running or while either connection lacks a server or database. Clicking it calls `checkDestination` first. On `destination_not_local` it shows `The destination must be a SQL Server on this computer.`; on `destination_is_source` it shows `The destination can't be the same database as the source.`; in both cases no dialog opens.
  - `ConfirmDropDialog`: title `Replace local database?`; body `This will delete <database> on <server> and rebuild it from <source database> on <source server>. Anything you changed locally will be lost.`; field label `Type <database> to confirm`; `Replace database` (danger) is enabled only when the field matches the name exactly.
  - `RunPanel` (shown once a run starts): step list `Extract schema`, `Prepare database`, `Create objects`, `Copy data`, `Update sequences`, each `Waiting` / `In progress` / `Done` as text with an icon (never colour alone); `Create objects 120 / 430`; `Copy data 14 / 62 tables` and the current table with `1,200,000 / 3,400,000 rows`. On done: `Refresh complete`, `<tables_copied> tables, <rows_copied> rows copied`; when `skipped` isn't empty, a warning section `<n> objects couldn't be created and were skipped` listing each object (mono) and its error; tables in `tables_skipped` are listed as `Data not copied because the table couldn't be created`. On failure: `Refresh failed during <step>`, the table if any, the message, and the `output` in a collapsible mono block.
  - `SetPasswordDialog` opens when `needsPassword`. Title `Protect your saved connections`; body `Choose a password to encrypt your connection details. There's no way to recover it. If you forget it, you'll need to enter your connections again (your table selections are kept).`; fields `Password` and `Confirm password`; `Save` is enabled only when they match and aren't empty; `Skip` leaves connections unsaved.

- [ ] **Step 1:** Write failing tests: `remote destination blocked before confirm`; `confirm requires exact database name`; `progress events render steps and rows` (feed events through a mocked `onRefreshProgress`); `summary lists skipped objects`; `failure shows step and output`; `set password requires matching fields`.
- [ ] **Step 2:** `npm test`. Expect FAIL. Implement. Expect PASS.
- [ ] **Step 3:** Manual end-to-end on the Mac: with Docker up, `npm run tauri dev`, then enter source `localhost,14331`/`SeedDb` and dest `localhost,14332`/`SeedLocal` with SQL auth, untick `dbo.AuditLog`, and refresh. The summary lists the two remote views; set a password. Restart the app, unlock it, and confirm the fields and the `AuditLog` untick are restored. Use `Start fresh` and confirm the untick is still restored after re-entering the source.
- [ ] **Step 4:** Commit: `feat: refresh run, confirmation, progress and summary`.

---

### Task 14: Windows checklist and docs

**Files:**
- Create: `docs/windows-checklist.md`
- Modify: `CLAUDE.md` (project state, test commands, Docker pointer)

- [ ] **Step 1:** Write the checklist for the user's Windows laptop: build with `npm run tauri build`; the sqlpackage dialog appears when it isn't installed and clears after installing and selecting Check again (once for each install route: `dotnet tool` and MSI); Windows auth to the local instance (default and named instance) with Test connection; SQL login to test; a refresh against the real test database (skipped objects listed, row counts spot-checked against test); the guard refuses the test server as destination; unlock, Start fresh, and selections kept.
- [ ] **Step 2:** Update `CLAUDE.md`'s Project state and Commands (`npm test`, `cargo test -- --ignored` with Docker).
- [ ] **Step 3:** Commit: `docs: Windows verification checklist and project state`.
