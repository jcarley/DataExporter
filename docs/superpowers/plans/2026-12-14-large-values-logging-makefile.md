# Large Values, Run Logs and Makefile Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Copy `xml` and over-64 KB values exactly, write a secret-free log for every refresh run, and add a Makefile that runs the app and cross-builds `DataExporter.exe` on the Mac.

**Architecture:**
- `refresh.rs` gains an insert path:
  - Parameterised multi-row `INSERT`s, with identity values kept.
  - Used directly for tables with an `xml` column, and as a fallback when bulk copy hits the 64 KB limit.
  - The fallback reconnects, clears the table with `DELETE`, and starts the copy over.
- A new `runlog.rs` holds a `RunLog` writer.
  - The command creates it and passes it into `refresh::run`.
  - It scrubs every line and never fails the run.
- The frontend:
  - learns the log path from a first `logFile` event;
  - lists slow-copied tables in the run summary;
  - reveals the log file with the opener plugin.
- A Makefile wraps npm, cargo and cargo-xwin.

**Tech Stack:** Rust 2024, tiberius 0.13, Tauri 2, `time` 0.3 (new direct dep, already in Cargo.lock), React 19 + Zustand, Vitest, Docker SQL Server 2022, cargo-xwin + Homebrew LLVM.

**Spec:** `docs/superpowers/specs/2026-12-14-large-values-logging-makefile-design.md`. It builds on `docs/superpowers/specs/2026-12-14-local-refresh-design.md`.

## Global Constraints

- Values copied by either path must be byte-identical to the source. The SHA-256-per-value test, `refresh_copies_every_column_type_exactly`, is the measure.
- Still refused before anything is dropped: `hierarchyid`, `geometry`, `geography`, `sql_variant`, temporal tables and memory-optimized tables. `xml` is no longer refused.
- Each insert statement: at most 1,000 rows and at most 2,000 parameters. Rows per statement = `max(1, min(1000, 2000 / column_count))`.
- `TableRows` progress is emitted at most every 10,000 rows and at table end, for both paths.
- A fallback is never silent. The table goes in `RunSummary.tables_row_by_row`, shown in the UI as "Copied row by row (large values)", and the log line names the trigger.
- The log lives in `~/.dataexporter/logs/refresh-YYYY-MM-DD-HHMMSS.log`, in local time (UTC if the offset can't be read), UTF-8. Keep the newest 20.
- Never in a log: any password in raw or ADO-escaped form (`sqlpackage::secrets` for both connections), connection strings, or row values.
- A log I/O failure never fails or stops a run.
- The Makefile runs on macOS. `make windows` writes `dist-windows/DataExporter.exe` with no installer. No password is hard-coded anywhere.
- Project rules in CLAUDE.md still apply: no `style` attributes, token colours only, every `invoke`/plugin call in `src/lib/`, and never colour alone.
- Commit messages end with a blank line, then `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. **A `(max)` table whose large value comes after many small rows.** The bulk load fails mid-stream. The fallback must start from an empty table, so no duplicate rows and no primary-key violation, and must use new connections. Test: `refresh_falls_back_mid_stream_without_duplicates` (Task 2).
2. **A table with an identity column and a foreign key pointing at it**, copied by the insert path. Identity values must be kept, and `DELETE` (not `TRUNCATE`) must work despite the FK. Same test as 1: the seed table is referenced by a child table.
3. **A failure before the run gets going** (guard refusal, source unreachable). The log must still exist and record the error, and the UI must still show its path. Test: `failed_run_writes_log_without_password` (Task 3) and the store test in Task 4.
4. **A password appearing in a SQL Server or sqlpackage error message.** It must be scrubbed in the log as well as on screen. Test: the `RunLog` unit test `scrubs_every_write` (Task 3).
5. **`xml` with an XML declaration, or with non-ASCII text.** It must round-trip exactly as the xml value. Test: the `dbo.Documents` rows in the Task 2 seed, checked by hash.

---

### Task 1: Spike — large parameters and pass-through values

The spike checks that tiberius 0.13 can send what the insert path needs. Its test stays in the suite. **If any assertion can't be made to pass, stop and report BLOCKED** with what fails. The design depends on this.

**Files:**
- Modify: `src-tauri/tests/integration.rs`

**Interfaces:**
- Produces: a confirmed way to bind a source value as a query parameter. Either `ColumnData<'static>` implements `IntoSql` directly, or the task writes `fn to_param(v: ColumnData<'static>) -> <bindable type>` in `refresh.rs`. Write the outcome in the report and as a code comment at the top of the test.

- [ ] **Step 1: Write `insert_parameters_round_trip_large_values` (ignored, like the others)**

The test does four things:
- Creates `dbo.ParamProbe (Id int, N nvarchar(max), V varchar(max), B varbinary(max), X xml)` in `SeedLocal` on dest.
- Reads one row from the source: `SELECT 1, REPLICATE(CAST(N'é' AS nvarchar(max)), 100000), REPLICATE(CAST('a' AS varchar(max)), 200000), CAST(REPLICATE(CAST('b' AS varchar(max)), 150000) AS varbinary(max)), CAST(N'<?xml version="1.0" encoding="utf-16"?><r a="ü">x</r>' AS nvarchar(max))`.
- Binds each of that row's values, unconverted, into `INSERT dbo.ParamProbe VALUES (@P1, @P2, @P3, @P4, @P5)`.
- Asserts:
  - `DATALENGTH` of N, V and B on dest is 200000, 200000 and 150000;
  - `HASHBYTES('SHA2_256', ...)` matches the same expression on the source;
  - `CAST(X AS nvarchar(max))` equals `<r a="ü">x</r>`.

- [ ] **Step 2: Run it against Docker**

Run: `cd src-tauri && DX_SOURCE=localhost,14331 DX_DEST=localhost,14332 DX_PASSWORD=$DX_PASSWORD cargo test --test integration insert_parameters_round_trip_large_values -- --ignored`
Expected: PASS. If binding `ColumnData` directly doesn't compile, add the smallest `to_param` conversion and re-run.

- [ ] **Step 3: Commit**: `test: prove tiberius parameters carry large and xml values`

---

### Task 2: Insert path, xml support and bulk fallback

**Files:**
- Modify: `src-tauri/src/refresh.rs`, `docker/seed.sql`, `src-tauri/tests/integration.rs`

**Interfaces:**
- Consumes: Task 1's binding route.
- Produces:
  - `RunSummary.tables_row_by_row: Vec<String>` (serde `tablesRowByRow`), with table keys in copy order.
  - `Table.has_xml: bool`.
  - `async fn insert_table(src: &mut Client, dst: &mut Client, t: &Table, emit: &impl Fn(RefreshEvent)) -> tiberius::Result<u64>`.
  - `fn is_too_large(e: &tiberius::error::Error) -> bool`, which matches `Error::BulkInput` containing "exceed column limit" (the current `copy_error` matcher).
  - `fn rows_per_insert(columns: usize) -> usize`.
  - `copy_error` is removed, since the over-64 KB error no longer surfaces.

- [ ] **Step 1: Unit test `rows_per_insert`**

Assert:
- `rows_per_insert(1) == 1000`
- `rows_per_insert(2) == 1000`
- `rows_per_insert(3) == 666`
- `rows_per_insert(2000) == 1`
- `rows_per_insert(2500) == 1`

Run `cargo test rows_per_insert`, see it FAIL, implement it, see it PASS.

- [ ] **Step 2: Seed (append to `docker/seed.sql`, idempotent like the rest)**

- **`dbo.Documents`:** `(Id int IDENTITY(1,1) PRIMARY KEY, Title nvarchar(100) NOT NULL, Body xml NULL)`, four rows:
  - a plain `<doc>a</doc>`;
  - one with an XML declaration and non-ASCII text (`<?xml version="1.0"?><doc>ü 東京</doc>`);
  - a NULL;
  - a 300 KB `<doc>` built with `REPLICATE`.
- **`dbo.Notes`:** `(Id int IDENTITY(1,1) PRIMARY KEY, Body nvarchar(max) NULL)`.
  - 5,000 small rows, then one 200 KB row (Id 5001).
  - Then delete Id 17, so there's an identity gap to keep.
- **`dbo.NoteTags`:** `(Id int PRIMARY KEY, NoteId int NOT NULL REFERENCES dbo.Notes(Id))`, with 10 rows.
- Remove `dbo.BigText`. `dbo.Notes` replaces it.

Re-seed with `docker compose -f docker/compose.yml run --rm seed`.

- [ ] **Step 3: Write the failing integration tests**

- **Replace** `refresh_fails_loudly_on_value_over_64kb` **with** `refresh_falls_back_mid_stream_without_duplicates`. Refresh `dbo.Notes` and `dbo.NoteTags`, then assert:
  - `tables_row_by_row == ["dbo.Notes"]`;
  - dest row count is 5,000 and `MAX(Id)` is 5001;
  - Id 17 is absent;
  - `IDENT_CURRENT('dbo.Notes') == 5001`;
  - every `HASHBYTES('SHA2_256', CONVERT(varbinary(max), Body))` per Id matches the source (same pattern as `refresh_copies_every_column_type_exactly`);
  - `dbo.NoteTags` has 10 rows.
- **Add** `refresh_copies_xml_tables`. Refresh `dbo.Documents`, then assert:
  - `tables_row_by_row == ["dbo.Documents"]`;
  - 4 rows, with identity values kept;
  - the per-row SHA-256 of `CONVERT(varbinary(max), CAST(Body AS nvarchar(max)))` matches the source.
- **Change** `refresh_rejects_unsupported_table` to loop over `["geography"]` only.
- **Check** that `refresh_copies_every_column_type_exactly` still asserts `tables_row_by_row` is empty, because `dbo.AllTypes` stays on the bulk path.

Run the integration suite and see the new tests FAIL.

- [ ] **Step 4: Implement in `refresh.rs`**

- **`resolve_tables`:** drop `'xml'` from the refusal list. Add a column (`CASE WHEN EXISTS (... TYPE_NAME(c.system_type_id) = 'xml') THEN 1 ELSE 0 END`) to set `has_xml`.
- **Shared column list:** factor the column-list query out of `copy_table` into `async fn copy_columns(src, t) -> tiberius::Result<Vec<(String, String)>>`, so both paths share the casts. Add `WHEN TYPE_NAME(c.system_type_id) = 'xml' THEN 'CAST(' + QUOTENAME(c.name) + ' AS nvarchar(max))'`.
- **`insert_table`:**
  1. Disable constraints and triggers.
  2. Run `SET IDENTITY_INSERT {q} ON` when `OBJECTPROPERTY(OBJECT_ID(@P1), 'TableHasIdentity') = 1` on dest.
  3. Stream source rows and buffer `rows_per_insert(cols.len())` rows.
  4. Build `INSERT INTO {q} (cols) VALUES (@P1, …), (…)` and bind values in row order.
  5. Emit `TableRows` every 10,000 rows and at the end.
  6. Run `SET IDENTITY_INSERT OFF`, then re-enable constraints and triggers exactly as `copy_table` does.
- **Choosing the path in `run`:**
  - `has_xml` → `insert_table`, and push the key to `tables_row_by_row`.
  - Otherwise → `copy_table`. If it returns an error with `is_too_large(&e)`:
    1. Reconnect both: `src = db::connect(source, &source.database)` and `dst = db::connect(dest, &dest.database)`, labelled step "data" on failure.
    2. Run `DELETE FROM {q}` on `dst`, then `insert_table`.
    3. Push the key to `tables_row_by_row`.
  - Any other error → `fail("data", Some(key), e)`, as today.

- [ ] **Step 5: Run everything**

- `cargo test`
- `cargo clippy --all-targets` (no new warnings)
- the full integration suite (`--ignored --test-threads=1`)

All pass.

- [ ] **Step 6: Commit**: `feat: copy xml and over-64 KB values with an insert path and bulk fallback`

---

### Task 3: Run log (backend)

**Files:**
- Create: `src-tauri/src/runlog.rs`
- Modify: `src-tauri/src/lib.rs` (declare the module), `src-tauri/Cargo.toml`, `src-tauri/src/refresh.rs`, `src-tauri/src/sqlpackage.rs`, `src-tauri/src/commands.rs`, `src-tauri/tests/integration.rs`

**Interfaces:**
- Consumes: `sqlpackage::scrub`; `sqlpackage::secrets`, made `pub(crate)`; `RunSummary.tables_row_by_row` from Task 2.
- Produces:
  - `pub struct RunLog`, with:
    - `pub fn create(dir: &Path, secrets: Vec<String>) -> RunLog`. It never fails: on error it returns a disabled log.
    - `pub fn disabled() -> RunLog`.
    - `pub fn path(&self) -> Option<&Path>`, which is `None` when disabled.
    - `pub fn line(&mut self, text: &str)`: a timestamp prefix, then scrubbed text; multi-line text is indented by 2 spaces.
    - `pub fn block(&mut self, title: &str, body: &str)`.
  - `const KEEP: usize = 20`, and `fn prune(dir: &Path)`, which deletes all but the newest `KEEP - 1` `refresh-*.log` files before a new one is created.
  - `RefreshEvent::LogFile { path: Option<String> }`, serialised as `{ kind: "logFile", path }`.
  - `refresh::run` takes an added last parameter, `log: &mut RunLog`.
  - `sqlpackage::extract` and `sqlpackage::script` return `Result<String, AppError>`: the scrubbed combined stdout and stderr on success.
  - `fn log_dir(app: &AppHandle) -> Result<PathBuf, AppError>` in commands.rs, returning `settings_dir(app)?.join("logs")`.
- Cargo: add `time = { version = "0.3", features = ["formatting", "local-offset", "macros"] }`.

- [ ] **Step 1: Unit tests in `runlog.rs` (tempdir), RED first**

- `creates_named_file`: the file name matches `^refresh-\d{4}-\d{2}-\d{2}-\d{6}\.log$`, and `path()` is `Some`.
- `scrubs_every_write`: the secrets are `["p@ss", "'p@ss'"]`. After `line("login failed for p@ss")` and `block("out", "x 'p@ss' y")`, the file contents contain no `p@ss` and do contain `***`.
- `prune_keeps_newest_20`: create 25 files named `refresh-2026-01-01-0000NN.log`. After `create`, exactly 20 `refresh-*.log` files remain: 19 old ones plus the new one, and the oldest are gone.
- `unwritable_dir_is_disabled`: point `dir` at an existing *file*. `path()` is `None`, and `line` doesn't panic.

- [ ] **Step 2: Implement `RunLog`**

- Buffered writes are fine, but flush after every line, so a crash keeps what was written.
- Any I/O error sets the log to disabled and is otherwise ignored.

Run the unit tests: PASS.

- [ ] **Step 3: Wire logging into `refresh::run` and `start_refresh`**

**`start_refresh`:**
- Builds `RunLog::create(&log_dir(&app)?, secrets)` from both connections' `sqlpackage::secrets`.
- If `log_dir` fails, uses `RunLog::disabled()`.

**`run`:**
1. As its first action, emits `LogFile { path }`, before the guard.
2. Logs the header:
   - app version (`env!("CARGO_PKG_VERSION")`) and `std::env::consts::OS`;
   - the sqlpackage path;
   - each connection's server, database, auth kind, user and trust-certificate setting (never the password);
   - the selected keys.
3. After connecting, logs each server's `SELECT @@VERSION, SERVERPROPERTY('Edition')`, the source collation, and each resolved table's row count.

**Inside `run`:**
- Every emitted `RefreshEvent` is also written as a line. Wrap `emit` in a local closure that logs, then emits.
- Each step's duration.
- The schema batch count, and each skipped batch with its object, its full error, and the first 500 chars of its SQL.
- Per table: the path (`bulk`, `insert (xml column)`, or `bulk → insert (value over 64 KB: <error>)`), the rows copied and the duration.
- sqlpackage extract and script output, from the new return values, as blocks.
- At the end:
  - **Success:** the summary counts and the lists.
  - **Failure:** the full `AppError` (step, table, message, output) before returning it.

Structure it so every early `?` is logged: have `run` call an inner `run_inner` and log its `Err`.

- [ ] **Step 4: Integration tests**

Update the `refresh_with` helper to pass a `RunLog` in a tempdir, and return its path alongside the result.

- `successful_run_writes_log`: refresh `dbo.Customer`, then assert the log:
  - contains `@@VERSION` text (`Microsoft SQL Server`), the step names, `dbo.Customer` and the summary line;
  - does not contain `DX_PASSWORD`'s value.
- `failed_run_writes_log_without_password`: use a wrong-password source copy, then assert:
  - the run errors;
  - the log exists and contains the error;
  - the log contains neither the wrong password nor the real one.

- [ ] **Step 5: Run everything**

- `cargo test`
- `cargo clippy --all-targets`
- the full integration suite

All pass.

- [ ] **Step 6: Commit**: `feat: write a scrubbed log file for every refresh run`

---

### Task 4: Frontend — log link and row-by-row tables

**Files:**
- Modify: `src/lib/exporterClient.ts`, `src/stores/exporterStore.ts`, `src/components/RunPanel.tsx`, and their tests

**Interfaces:**
- Consumes: the `logFile` event and `RunSummary.tablesRowByRow` from Tasks 2–3.
- Produces:
  - `RefreshEvent` gains `{ kind: "logFile"; path: string | null }`.
  - `RunSummary.tablesRowByRow: string[]`.
  - `Run.log?: string | null` (undefined until the event arrives).
  - `revealLog(path: string): Promise<void>` in `exporterClient.ts`, which wraps `revealItemInDir` from `@tauri-apps/plugin-opener`. `opener:default` already allows it.

- [ ] **Step 1: Failing tests**

- **Store:** `applyEvent` with `logFile` sets `run.log`. The log survives a later `failed` status: a test where `startRefresh` rejects after a `logFile` event leaves `run.log` set.
- **RunPanel:**
  - With `run.log` set, it shows the file name (basename only, in Geist Mono) and a **Show log file** outline button that calls `revealLog` with the full path.
  - With `run.log === null`, it shows the text "Log unavailable for this run." and no button.
  - Both apply during running, done and failed states.
  - A done summary with `tablesRowByRow: ["dbo.Notes"]` shows "Copied row by row (large values)" with the table listed, styled like the existing `tablesSkipped` list.

Run `npm test` and see them FAIL.

- [ ] **Step 2: Implement**

Use existing tokens and components only, following the `tablesSkipped` markup.

- [ ] **Step 3: Verify**: `npm test` and `npm run build` pass.

- [ ] **Step 4: Commit**: `feat: show the run log and row-by-row tables in the run panel`

---

### Task 5: Makefile, Windows exe and docs

**Files:**
- Create: `Makefile`
- Modify: `src-tauri/tauri.conf.json`, `.gitignore`, `docker/README.md`, `docs/windows-checklist.md`, `CLAUDE.md`

**Interfaces:** none. Targets: `setup`, `dev`, `build`, `windows`, `test`, `test-integration`, `clean-windows`, and `help` (the default).

- [ ] **Step 1: `tauri.conf.json`**

Set `"productName": "Data Exporter"` and `"mainBinaryName": "DataExporter"`. Also set the window title to "Data Exporter" and the size to 1200×800.

- [ ] **Step 2: Write the Makefile**

- **`setup`:**
  - `npm install`.
  - `brew list llvm >/dev/null 2>&1 || brew install llvm`.
  - `command -v cargo-xwin >/dev/null || cargo install --locked cargo-xwin`.
  - `rustup target add x86_64-pc-windows-msvc`.
- **`dev`:** `npm run tauri dev`.
- **`build`:** `npm run tauri build`.
- **`windows`:**
  1. Echo a line saying the first run downloads the Windows SDK and CRT through cargo-xwin and accepts Microsoft's licence for them.
  2. Run `PATH="$(brew --prefix llvm)/bin:$PATH" npm run tauri build -- --runner cargo-xwin --target x86_64-pc-windows-msvc --no-bundle`.
  3. `mkdir -p dist-windows`, then copy `src-tauri/target/x86_64-pc-windows-msvc/release/DataExporter.exe` to `dist-windows/DataExporter.exe`.
  4. Echo the path.
- **`test`:** `npm test`, then `cd src-tauri && cargo test`.
- **`test-integration`:**
  - Fail with a clear message if `DX_PASSWORD` is unset.
  - Run with `DX_SOURCE=localhost,14331 DX_DEST=localhost,14332` and the repo-local sqlpackage on `PATH`, if `.superpowers/tools` exists, plus `DOTNET_ROLL_FORWARD=Major`.
  - Command: `cargo test --test integration -- --ignored --test-threads=1`.
- **`help`:** a one-line description of each target.

Add `dist-windows/` to `.gitignore`.

- [ ] **Step 3: Prove it**

Run `make setup`, then `make windows`, then `file dist-windows/DataExporter.exe`.
Expected: `PE32+ executable (GUI) x86-64, for MS Windows`.

If cross-compiling can't be made to work, don't paper over it. Report DONE_WITH_CONCERNS with the error, and make `make windows` print the laptop fallback: `npm run tauri build -- --no-bundle`, then use `src-tauri\target\release\DataExporter.exe`.

Also run `make test`: it passes.

- [ ] **Step 4: Docs**

- **`docs/windows-checklist.md`:**
  - Getting the app: copy `dist-windows/DataExporter.exe` to the laptop and run it.
  - If it doesn't open, install the Microsoft Edge WebView2 runtime.
  - Checks:
    - a refresh including a table with `xml` or large values lists it under "Copied row by row";
    - **Show log file** opens Explorer on the log;
    - the log has no password in it.
- **`docker/README.md`:** mention `make test-integration`.
- **`CLAUDE.md`:** in Commands, add the make targets. In Architecture, add `runlog` to the module list. In Project state, mention run logs in `~/.dataexporter/logs` and the row-by-row fallback.

- [ ] **Step 5: Commit**: `build: Makefile with dev, test and Windows exe targets`
