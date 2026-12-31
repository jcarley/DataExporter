# Verification checklist

Tick each item. Part 1 runs on the Mac with Docker; part 2 on the Windows laptop before the team uses the app. Setup for the containers: `docker/README.md`.

## 1. GUI end-to-end on the Mac (Docker)

- [ ] Start the containers (`docker compose -f docker/compose.yml up -d`) and run `npm run tauri dev`.
- [ ] Source: server `localhost,14331`, database `SeedDb`. Destination: `localhost,14332`, database `SeedLocal`. SQL auth on both, user `sa`, the password from `docker/README.md`, "Trust server certificate" ticked.
- [ ] Untick `dbo.AuditLog`.
- [ ] Refresh, typing `SeedLocal` to confirm. It finishes, and the summary lists `View [dbo].[RemoteCustomers]`, `View [dbo].[RemoteCustomerCount]` and `Procedure [dbo].[RemoteCustomerProc]` as skipped.
- [ ] Before refreshing, **Save** the setup, naming it and setting a password when asked. Make the refresh fail (stop the destination container), restart the app, unlock: the setup opens with its connections and the AuditLog untick.
- [ ] **Save as** a second name with AuditLog ticked. Switching between the two changes the tick; switching with unsaved changes asks first.
- [ ] Restart, choose Start fresh (confirm), re-enter the source: the AuditLog untick is still restored.
- [ ] Restart, unlock, and select Refresh straight away without testing either connection: the table list has loaded, the run copies data (not "0 tables"), and the AuditLog untick is still restored afterwards.

## 2. Windows laptop

- [ ] SQL Server Configuration Manager: under SQL Server Network Configuration, enable TCP/IP for the local instance and restart the service (Developer and Express editions ship with it off; the app only connects over TCP). For a named instance, also start the SQL Server Browser service, or connect with `host,port` instead.
- [ ] Get the app: download `DataExporter.msi` from the newest GitHub release and install it. The app opens from the Start menu.
- [ ] On a laptop or VM without WebView2 (check with the command in the README), install the MSI: WebView2 is installed too and the app opens.
- [ ] Install a newer MSI over an older version: one Data Exporter entry in Installed apps, with the new version, and the saved setups are still there.
- [ ] Uninstall it: the app is gone and `%USERPROFILE%\.dataexporter` is still there.
- [ ] To test a build that isn't released, copy `dist-windows/DataExporter.exe` (built on the Mac with `make windows`) to the laptop and run it. It needs WebView2 already installed. Without the Mac build: `npm install`, then `npm run tauri build -- --no-bundle`, and run `src-tauri\target\release\DataExporter.exe`.
- [ ] After the first launch, `%USERPROFILE%\.dataexporter\logs\app.log` exists and shows the version, the webview version, "page loaded" and `connections_exist: ok`. After testing a connection it has no password in it.
- [ ] Startup failure: close the app, rename `%LOCALAPPDATA%\com.compeer.dataexporter` and put an empty file with that name in its place. Opening the app shows "Data Exporter couldn't start" with the path of the log, and the log has the reason. Undo the rename.
- [ ] sqlpackage not installed: the blocking dialog appears. Install via `dotnet tool install -g microsoft.sqlpackage`, select Check again: the dialog clears.
- [ ] Uninstall that, repeat with the MSI install from Microsoft's sqlpackage download page (found under `C:\Program Files\Microsoft SQL Server\<170|160|150>\DAC\bin\`).
- [ ] Windows auth to the local default instance: Test connection succeeds.
- [ ] Windows auth to a named instance (`.\NAME` or `machine\NAME`): Test connection succeeds.
- [ ] SQL login to the test server: Test connection succeeds.
- [ ] One connection with "Trust server certificate" unticked: it connects, or fails with an error message. If a "Data Exporter stopped working" message appears and the app closes, the TLS library found no trusted root certificates on this machine (the release build aborts on that panic); report it with `app.log`.
- [ ] Refresh from the real test database into local, with the destination using Windows authentication. Objects that can't be created (linked-server views/procs) are listed as skipped. Spot-check row counts of a few tables against test.
- [ ] During Copy data, up to four tables show at once, each with a bar that fills, and the finished count ends at the total. Note how long `Data finished in` in the log says it took.
- [ ] In the table list, tables with an `xml` or `image` column say "Row by row" and ones that could hold a value over 64 KB say "May copy row by row". Compare them with the summary after a refresh.
- [ ] A refresh that includes a table with an `xml` or `image` column, or large values, marks it "row by row" in the summary's table list.
- [ ] The summary lists every copied table with its rows, size and time, slowest first. Compare a big table's size with "Data space" in SSMS (table Properties, Storage).
- [ ] Disconnect the VPN or network during Copy data: the run fails with a connection error within about five minutes instead of staying on "In progress".
- [ ] **Show log file** opens Explorer on the log (`%USERPROFILE%\.dataexporter\logs\refresh-*.log`), and the log has no password in it.
- [ ] In **Logs**, tick a log and delete it: after one question its row and its file are gone, and the newest log left opens.
- [ ] **Logs** in the menu lists that run with the right date, time and outcome; **Copy** puts the log on the clipboard; **Open logs folder** opens Explorer in `%USERPROFILE%\.dataexporter\logs`.
- [ ] Open the new version over saved connections from the previous one: after unlocking, they appear as a setup named after the source database.
- [ ] Guard: set the destination to the test server. The refresh is refused.
- [ ] Restart, unlock with the password; Start fresh; the last table selection for the source is kept.

## Things to watch on Windows

No fixes planned, just look:

- A console window flashing when sqlpackage runs.
- Connecting to the test server by IP address needs "Trust server certificate" ticked (certificate IP names aren't validated).
- "Test connection" against an unreachable host can take a minute or two to fail (no connect timeout yet).
- "Connection refused" to a local instance usually means TCP/IP is disabled (see the first Windows step).
- Large values (tiberius 0.13 bulk limits): tables with an `xml` or `image` column, or a `varchar(max)`, `nvarchar(max)` or `varbinary(max)` value over 64 KB, are copied row by row with INSERTs. Note which test tables take that path and how long they take.
