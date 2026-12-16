# DataExporter: refresh a local SQL Server database from test

Date: 2026-12-14

## Intent

Developers on the team keep a local copy of a shared test SQL Server database on their Windows laptops. Every so often (infrequently) they need to refresh it: get the current schema (tables, views, functions, stored procedures, etc.) and the table data from test. Full backups are ~13GB and the team does not want to copy them around. The app copies schema and data straight from the test server to the laptop's local SQL Server, and remembers the last run so the next refresh is nearly one click.

## Goals

- Rebuild a local database from scratch so it matches the test database's schema (all programmable objects and tables), including objects added or altered in test since the last refresh.
- Copy data for the tables the user selects; unselected tables still exist locally, but empty.
- Support multiple authentication options per connection: SQL Server login (test today) and Windows integrated security (laptops today).
- Save connection details, credentials and options from the last successful run in an encrypted file, unlocked by a user password each session.
- Check at startup that `sqlpackage` is installed; if not, show install instructions.

## Non-goals

- Incremental/diff sync, or preserving local changes. A refresh drops the local database.
- Export to a portable file for later import, or sharing exports between people.
- Users, logins, roles and permissions (they reference test-server logins).
- Named profiles, multiple saved configurations, scheduling, or a CLI.
- Data masking or row filtering.
- macOS/Linux as a shipped target. The app must still build and run on macOS for development (see Testing).

## Anti-goals

- Dropping the wrong database. A refresh must never drop a database without explicit confirmation of its name and server.
- Storing passwords in plain text anywhere: the selections file, logs, or error messages.
- A refresh that reports success but left the database silently incomplete.

## Constraints

- Target: Windows laptops with SQL Server installed natively (not Docker). Laptops can reach the test server directly.
- Source: test SQL Server (2022 or newer), SQL login. Destination: local SQL Server 2022 Developer edition (no 10GB size cap), Windows integrated security.
- The test database has objects referencing linked servers; these must be skipped, not block the refresh.
- Database size: ~13GB backups; some tables have millions of rows, so data must stream (no whole-table buffering) and show progress.
- Stack and UI design: as in `CLAUDE.md` (Tauri 2, React 19, Flowbite, Clean slate design, strict CSP, IPC calls behind `src/lib/`).
- `sqlpackage` is an accepted external dependency.

## Approaches considered

1. **sqlpackage only:** export a `.bacpac` (schema + data, `TableData` to select tables) and import it. Least code, but writes a large temp file, coarse progress, and the bacpac export validates for Azure compatibility (fails on cross-database references, objects that don't compile), which can block a refresh outright.
2. **All Rust:** script DDL from the catalog ourselves, bulk-copy data. No dependency, full control, but generating correct `CREATE TABLE` (computed columns, defaults, identity, indexes, triggers, user-defined types, dependency order) is the largest build by far.
3. **Hybrid (chosen):** `sqlpackage` extracts a schema-only `.dacpac` and turns it into a create script, which the app runs batch by batch so failures can be skipped; Rust streams the data table by table with `tiberius` bulk copy. Microsoft handles the hard part (DDL and its order), schema-only extraction can skip compile verification, no large temp file, and data progress is ours. Cost: `sqlpackage` must be installed, handled by the startup check.

The user chose the hybrid.

## Design

### Startup

1. **sqlpackage check.** Look for `sqlpackage.exe` on `PATH`, then `%USERPROFILE%\.dotnet\tools\`, then the standard DAC install folders (`C:\Program Files\Microsoft SQL Server\<version>\DAC\bin\`). If not found, show a blocking dialog with install instructions: `dotnet tool install -g microsoft.sqlpackage`, or the link to Microsoft's sqlpackage download page. It has a **Check again** button that re-runs the search without restarting the app.
2. **Unlock connections.** If `connections.enc` exists, prompt for the password to decrypt it and prefill the connection fields. A wrong password shows an error and lets the user retry. The prompt also offers **Start fresh**, which (after confirmation) deletes `connections.enc` only, for a forgotten password; table selections are kept. If no file exists, the connection fields start empty.

### Saved settings: two files (user decision, details my call)

> Replaced by `2026-12-16-named-setups-design.md`.

Both live in `%USERPROFILE%\.dataexporter\` (user decision) and are written only after a successful refresh. They're split so a forgotten password costs only the connection details, never the table selection (user decision).

**`connections.enc`: encrypted connection details**
- Contents (JSON before encryption): source and destination connection (server, database, auth mode, username, password if SQL auth, trust-server-certificate flag). Nothing else.
- Encrypted with a password the user enters and confirms the first time it's saved, i.e. after the first successful refresh (user decision). On later sessions they enter it to decrypt (user decision).
- My call: use the `age` crate's passphrase mode (scrypt key derivation + authenticated encryption), not hand-rolled crypto. The password is never written to disk. It is held in memory for the session, so saving after a later successful run doesn't prompt again.
- No recovery: a forgotten password means **Start fresh**, which deletes only this file. The dialog that sets the password says so.

**`selections.json`: plain, unencrypted table selection**
- Contents: the unticked tables (`schema.table`), keyed by source server + database (my call: so pointing the app at a different source database doesn't apply another database's selection). Holds no secrets.
- Readable at startup without the password; it's applied as soon as the source is known, whether that came from unlocking `connections.enc` or from typing it in after **Start fresh**.

### Main screen

One page in the app shell (one `PageHeader`):

```
Source (test)        server · database · auth [SQL login | Windows] · user · password   [Test connection]
Destination (local)  server · database · auth [Windows | SQL login]                     [Test connection]
Tables               search · select all / none
                     ☑ dbo.Customer   48,210 rows
                     ☐ dbo.AuditLog   9,812,004 rows
                     ...
                                                                        [Refresh local database]
Progress             Schema ✓ · Data 14/62 tables finished
                     Copying now: one line per table (up to 4) with a bar and its rows; total rows above
```

- Each connection supports SQL login and Windows integrated auth, plus a "trust server certificate" option (local instances usually have self-signed certs).
- The table list is loaded from the source with approximate row counts once the source connects. Labels mark tables that will be copied row by row (an `xml` or `image` column) or may be (a `(max)` column and at least 9 pages of long-value storage, the least a value over 64 KB needs).
- Selection persists as the set of **unticked** tables, so tables added in test since the last run appear ticked, and saved names that no longer exist are ignored.

### Refresh run

0. Guard (my call): refuse to run if the destination is not on this machine (`localhost`, `.`, `(local)`, `127.0.0.1`, or the machine name, each optionally with `\instance`) or if it names the same server and database as the source. This is a hard rule, not a warning; the confirm dialog alone can't stop a pasted test-server name.
1. Confirm: a dialog names the destination server and database and says it will be dropped and recreated. The user must type the database name to proceed.
2. Extract schema from source: `sqlpackage /Action:Extract` to a temp `.dacpac` in the OS temp folder. Schema only, application-scoped objects only (no logins), and skip extraction verification so objects that don't compile in test don't block the refresh.
3. Drop the destination database if it exists (`ALTER DATABASE ... SET SINGLE_USER WITH ROLLBACK IMMEDIATE; DROP DATABASE ...`).
4. Create schema, skipping what can't be created (user decision: skip and list). Test has objects that reference linked servers, which don't exist locally and aren't needed; this is the core reason the app exists. `sqlpackage /Action:Publish` is all-or-nothing, so instead (my call):
   - `sqlpackage /Action:Script` from the dacpac with `CreateNewDatabase=true` (and `AllowIncompatiblePlatform=true`, since test may be newer than the laptop's 2022), excluding users, logins, roles, role membership and permissions, writes a deploy script to the temp folder;
   - the app runs that script itself over `tiberius`, batch by batch (split on `GO`, with the script's SQLCMD variables such as `$(DatabaseName)` substituted and `:setvar`/`:on error` lines handled);
   - a batch that fails is recorded (object name, error) and skipped, and the run continues. Objects that depend on a skipped one will fail in turn and are recorded the same way.
   - At the end, the summary lists every skipped object with its error, so the run is complete but never silently incomplete. A failed `CREATE TABLE` is listed too, and that table's data step is skipped.
5. Data, up to four tables at once (since 2026-12-16; it was one at a time), largest first, each on its own pair of connections. Tables copied row by row (`xml`, `image`, or a value over 64 KB) come last, one at a time. The first failure stops the others. For each selected table:
   - disable the table's foreign key and check constraints (`NOCHECK CONSTRAINT ALL`) and triggers;
   - stream rows from source into a `tiberius` bulk insert, keeping identity values and skipping computed and `rowversion` columns;
   - report row progress.
   Afterwards the summary gives each table's time, including a restarted attempt, and the space its rows take in the local database (data pages, no nonclustered indexes). Both are also in the log; nothing else keeps them.
6. Re-enable constraints and triggers **without** re-validating existing rows (`CHECK CONSTRAINT ALL`, not `WITH CHECK`). Reason: a partial selection means foreign keys from a selected table can point at an empty, unselected one; validating would fail the run. The constraints are enforced for new rows locally.
6b. Set each sequence's current value to match the source (my call), so new rows don't collide with copied ones.
7. Delete the temp dacpac. Save `selections.json`, and save `connections.enc` (prompting to set the password if this is the first save).

On any failure other than a skippable schema batch (step 4): stop, show the step, the table (if any) and the error message, delete the temp dacpac, and leave the half-built database in place for inspection. Settings are not saved. `sqlpackage` output is captured and shown on failure.

### Backend shape

- Rust (`src-tauri/src/lib.rs`, splitting into modules as it grows): Tauri commands for: check sqlpackage, unlock/save/reset connections, load/save selections, test connection, list tables, start refresh (emits progress events), and cancel refresh if cheap to support.
- Frontend calls all of these through one client module in `src/lib/`.
- Passwords are passed to `sqlpackage` via its connection-string argument, which is visible to other processes on the same machine while it runs. Accepted for a developer laptop; note it in a code comment.

## Left to the builder

- Exact `sqlpackage` property names for steps 2 and 4, verified against current docs, and the exact rules for splitting and running the generated script.
- How `tiberius` bulk insert keeps identity values (check whether its bulk load supports a keep-identity option; otherwise find a working alternative and test it).
- Handling of special tables (system-versioned temporal tables, memory-optimized tables, tables with columns of type `sql_variant`/`hierarchyid`/spatial) if test has any: fail clearly rather than silently skipping.
- Whether cancel is supported in the first version.
- Module layout, store layout, and tests. Tests should at least cover connections encryption round-trip and wrong-password handling, Start fresh leaving selections intact, the table-selection merge (new and removed tables), the destination guard, and script splitting.

## Testing

The development Mac can't reach the real test server, and the user's Windows laptop isn't used for development with Claude. So (user decision, details my call):

- A `docker compose` file runs two SQL Server 2022 containers on the Mac: a "test" source and a "local" destination, both with SQL logins. A seed script builds a source database that exercises the risky paths: identity columns, foreign keys between selected and unselected tables, a sequence, a computed column, a trigger, and a view and procedure that reference a linked server (the skip-and-list path).
- The app runs on macOS against these containers using SQL auth on both sides. The local-destination guard accepts `localhost` with a port.
- Windows integrated auth and the Windows `sqlpackage` search paths can't be exercised on the Mac. They're kept small and isolated, and the user verifies them on the Windows laptop with a manual checklist before the team uses the app.
