# Large values, run logs and a Makefile

Follows the local refresh design (`2026-12-14-local-refresh-design.md`). Three independent changes; each can ship alone.

## Why

- **Large values.** Test has tables the refresh can't copy yet. tiberius 0.13's bulk load can't send `xml` and fails on any `(max)` value over 65,535 bytes. Today `xml` tables are refused before anything is dropped, and an over-64 KB value stops the run at that table. A developer who needs those tables gets no local copy.
- **Run logs.** When a refresh fails on a Windows laptop, the user grabs the log and pastes it into a Claude session on the Mac to diagnose and fix the bug. The log must be enough on its own: nobody can reproduce against the test server from the Mac.
- **Makefile.** One command to start the app, and one to produce a `DataExporter.exe` that runs on a Windows laptop, built on the Mac (where development happens).

## Goals

- Every table whose column types the app can read is copied with exact values, including `xml` and `(max)` values of any size.
- Most tables keep the fast bulk copy. Only tables that need it pay for the slow path.
- Each refresh run writes one self-contained, secret-free log file the user can find from the UI.
- `make dev`, `make windows` (and a few helpers) work from a fresh clone on the Mac.

## Non-goals

- A Windows installer (`.msi` / NSIS). The user wants only the `.exe`.
- Building on Windows. The Makefile runs on macOS.
- Logging outside refresh runs (Test connection, unlock, startup). Those errors already show on screen.
- Uploading or sending logs anywhere.
- `hierarchyid`, `geometry`, `geography`, `sql_variant`: still refused as today.

## Anti-goals

- A value that arrives changed: truncated, re-encoded or rounded. The new path must be byte-exact like the bulk path (same checksum test).
- A password, connection string or row data in a log file.
- A run reported successful when a table fell back and then failed partway.
- Logging that can fail a refresh. If the log file can't be written, the run continues and the UI says the log is unavailable.

## 1. Slow copy path for large values

### Approaches considered

- **A. Decide by column type:** every table with an `xml` or `(max)` column uses INSERTs. Simple, but `nvarchar(max)` is common and would slow many large tables that never hold a big value.
- **B. Fast first, fall back (chosen by the user):** `xml` tables go straight to INSERTs. Tables with `(max)` columns try bulk copy and fall back only on the over-64 KB error.
- **C. Measure first:** `MAX(DATALENGTH(...))` per `(max)` column, then choose. That scans the LOB data, costing about as much as the copy itself on the biggest tables.

### Behaviour

- `resolve_tables` stops refusing `xml`. It records per table whether it has an `xml` column.
- Copying a table:
  - **Has `xml`:** use the insert path directly.
  - **Otherwise:** bulk copy as today. If it fails with tiberius's "exceed column limit" bulk error (what `copy_error` matches now), fall back:
    1. The source row stream and the destination bulk load are mid-flight, so open fresh source and destination connections. Don't reuse the broken ones.
    2. `DELETE FROM` the destination table. `TRUNCATE` fails on tables referenced by a foreign key, even with constraints disabled.
    3. Copy the whole table with the insert path.
  - Any other bulk error fails the run as today.
- **Insert path:**
  - Read with the same column list and casts as bulk (money → decimal, nullable smalldatetime → datetime). Also read `xml` as `CAST(col AS nvarchar(max))`, which drops the XML declaration, so inserting the text back into the `xml` column converts cleanly.
  - Insert with parameterised multi-row `INSERT INTO t (cols) VALUES (...), (...)`. Each statement stays under SQL Server's 2,100-parameter and 1,000-row limits.
  - Use `SET IDENTITY_INSERT t ON` / `OFF` when the table has an identity column, so identity values are kept.
  - Constraints and triggers are disabled and re-enabled exactly as for bulk copy.
  - Progress events (`TableRows`) every 10,000 rows, as for bulk.
- The `RunSummary` gets a list of tables copied with the slow path. The UI shows them in the completed summary as "Copied row by row (large values): …". The log names each table and why (`xml` column, or a value over 64 KB). The fallback is never silent.
- Remove `copy_error`'s "can't be copied yet" message once the fallback exists. Keep the matcher that detects the error.

### Verify first (the plan's first task, before building on it)

The plan's first task is a spike against the Docker servers that checks:

- That tiberius 0.13 sends a parameter over 64 KB correctly for `nvarchar(max)`, `varchar(max)` and `varbinary(max)`. If it doesn't, the design needs revisiting before going further.
- That source row values can be passed straight through as parameters (a `ColumnData` → `ToSql` route), or whether each type needs converting.
- That `varchar` values in the source's collation code page round-trip exactly through a parameter.

### Tests

- Seed:
  - Add an `xml` column to `dbo.AllTypes` (or a new `dbo.Documents` table).
  - Add one table with an identity column, a foreign key reference to it, and a 200 KB `nvarchar(max)` row placed after several thousand small rows, so the fallback happens mid-stream.
- The existing byte-exact checksum test covers the new tables.
- Turn `refresh_fails_loudly_on_value_over_64kb` into "copies a value over 64 KB exactly and lists the table as copied row by row".
- Add a test that the `xml` table is copied and listed.

## 2. Run log

### Where

- `~/.dataexporter/logs/refresh-YYYY-MM-DD-HHMMSS.log` (local time), plain UTF-8 text.
- Keep the newest 20. Older ones are deleted at the start of a run.

### Content

The log is written for a reader (Claude) diagnosing a failure from the file alone. One timestamped line per entry; multi-line blocks are indented.

- **Header:**
  - app version (Cargo package version);
  - OS;
  - sqlpackage path and version;
  - source and destination server, database, auth kind (SQL or Windows), user name, and trust-certificate setting;
  - each server's `@@VERSION`, edition and source collation;
  - selected table keys with source row counts.
- **Each step:** start, end and duration, mirroring `RefreshEvent::Step`.
- **Schema:** the batch count, then every skipped batch with its object name, full SQL Server error, and the first 500 characters of its SQL.
- **Data:** per table:
  - path (bulk, insert, or bulk → insert fallback with the triggering error);
  - rows copied;
  - duration.
- **sqlpackage:** the full scrubbed output of extract and script, whether they succeed or fail.
- **End:** success with the summary counts, or the full `AppError` (step, table, message, output).

### Never in the log

- Passwords. Every line passes through the same scrubbing used for sqlpackage output (raw and ADO-escaped forms of both passwords).
- Connection strings.
- Row values.

### How

- A small `RunLog` writer in a new `src-tauri/src/runlog.rs`.
- `refresh::run` creates it and passes it down. Everything already flows through `run`, so no global logger or logging framework is needed (the controller's call).
- Every write is best-effort. An I/O error marks the log unavailable and the run carries on.
- `run` also logs each `RefreshEvent` it emits, so the log and the UI agree.
- The log path is reported to the frontend at run start (new event field or event).
- **UI:** the run panel shows the log file's name and an **Open log folder** button during and after a run, and especially on failure. It uses the opener plugin already in the app, wrapped in `exporterClient.ts`. If the log is unavailable, it says so in text.

### Tests

- **Unit:** scrubbing applies to every write, and a password in an error message never reaches the file.
- **Unit:** retention keeps 20.
- **Unit:** a write failure doesn't propagate.
- **Integration:** a successful run and a failed run each produce a log containing the header, the steps and the outcome, and not the password.

## 3. Makefile

Runs on macOS. Targets:

- `make setup`:
  - `npm install`;
  - `brew install llvm` (for `clang-cl` and `lld`), if missing;
  - `cargo install cargo-xwin`, if missing;
  - `rustup target add x86_64-pc-windows-msvc`.
- `make dev`: `npm run tauri dev`.
- `make build`: the Mac app (`npm run tauri build`).
- `make windows`:
  - Runs `npm run tauri build -- --runner cargo-xwin --target x86_64-pc-windows-msvc --no-bundle`, with LLVM on `PATH`.
  - Copies the binary to `dist-windows/DataExporter.exe`.
  - Set `mainBinaryName: "DataExporter"` in `tauri.conf.json` so the binary already has that name. Also set `productName` to "Data Exporter".
  - Add `dist-windows/` to `.gitignore`.
- `make test`: `npm test` and `cargo test`.
- `make test-integration`: the Docker integration suite with the env vars from `docker/README.md`. The password comes from `DX_PASSWORD` in the environment and is never hard-coded.

Notes:

- The first `make windows` downloads the Windows SDK and CRT headers through cargo-xwin, which accepts Microsoft's licence on the user's behalf. Say so in the target's echo line and in the README.
- The `.exe` needs the Microsoft Edge WebView2 runtime. Windows 10 and 11 normally have it. The Windows checklist gets one line: "If the app doesn't open, install the WebView2 runtime."
- Tauri calls cross-compiling to Windows experimental. If `make windows` can't be made to work on this Mac, the fallback is documenting `npm run tauri build -- --no-bundle` on the laptop. The plan must prove `make windows` produces a PE executable (`file dist-windows/DataExporter.exe`). Starting it is a Windows checklist item.

## Left to the builder

- The exact `RunLog` API and line format.
- How the log path reaches the frontend: an extra field on an existing event, or a new event.
- The insert batch size within the parameter limits.
- Whether the fallback reconnect reuses `db::connect` with the run's connections (expected).
