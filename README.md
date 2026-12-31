# DataExporter

A desktop app that rebuilds your local SQL Server database from a shared test server: tables, views, procedures, functions and the rows of the tables you tick.

> **Warning:** every refresh **deletes the local destination database** and creates it again. Anything you changed there is lost. The app asks you to type the database name first.

Objects that can't be created locally, such as views that use a linked server, are skipped and listed at the end.

## What you need

- A local SQL Server with TCP/IP enabled
- Microsoft's `sqlpackage` (the app shows how to install it if it's missing)

## Install

Download `DataExporter.msi` from the newest release on the [Releases page](https://github.com/jcarley/DataExporter/releases) and run it. It needs an administrator's approval. Run a newer MSI to upgrade; your saved setups are kept.

The app needs Microsoft's WebView2 Runtime, which most Windows 10 and 11 machines already have. If yours doesn't, the MSI downloads and installs it, so you need internet access during the install.

`DataExporter.exe`, on the same page, runs without installing, but only on a machine that already has WebView2.

## If the app doesn't open

Check whether WebView2 is installed. In PowerShell:

```powershell
$id = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
Get-ItemProperty "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\$id", "HKCU:\Software\Microsoft\EdgeUpdate\Clients\$id" -ErrorAction SilentlyContinue | Select-Object pv
```

A version number, such as `131.0.2903.86`, means it's installed. Nothing, a blank or `0.0.0.0` means it's missing: run `DataExporter.msi`, or install the Evergreen Runtime from [Microsoft's WebView2 page](https://developer.microsoft.com/en-us/microsoft-edge/webview2/#download-section).

If WebView2 is installed, look at `app.log` in `%USERPROFILE%\.dataexporter\logs`. It records each step of starting up and every action after that, without passwords; the last lines show where it stopped. If that folder can't be written, the log is in `%TEMP%\DataExporter`. No `app.log` at all means Windows never started the app: see the next section.

## If Windows blocks the app

`DataExporter.msi` and `DataExporter.exe` aren't signed, so Windows may stop them the first time you run a new version. The steps below use the exe; for the MSI, use its file name instead. Only unblock a copy you downloaded from this repository's [Releases page](https://github.com/jcarley/DataExporter/releases).

**1. Check the download.** In PowerShell, run this and compare the result with the `sha256` shown beside the file on the Releases page. If they differ, delete the file and download it again.

```powershell
Get-FileHash "$HOME\Downloads\DataExporter.exe"
```

**2. Unblock it.** Do this if you see "Windows protected your PC". Right-click the file, choose **Properties**, tick **Unblock** on the General tab and select **OK**. Or in PowerShell:

```powershell
Unblock-File "$HOME\Downloads\DataExporter.exe"
```

Then run the file. Repeat this for each new version you download.

**3. If it's still blocked, ask IT.** A message such as "This app has been blocked by your system administrator", "Your administrator has blocked this action" or "Windows cannot access the specified device, path, or file. You may not have the appropriate permissions to access the item" usually comes from a security policy that unblocking the file doesn't change. The app never started, so it has no log of this. Don't turn Defender off or try to work around it. Try to open the app, then get the details of the block straight away:

```powershell
Get-WinEvent -FilterHashtable @{ LogName = 'Microsoft-Windows-Windows Defender/Operational'; Id = 1121 } -MaxEvents 5 | Format-List TimeCreated, Message
```

Send IT the entry that names `DataExporter.exe`, the hash from step 1 and a link to the release, and ask them to allow the app. Event 1121 means a Defender attack surface reduction rule blocked it, and the ID in the message says which rule. If it finds no events, look for the other two kinds of policy, AppLocker (event 8004) and App Control (event 3077):

```powershell
Get-WinEvent -FilterHashtable @{ LogName = 'Microsoft-Windows-AppLocker/EXE and DLL'; Id = 8004 } -MaxEvents 5 | Format-List TimeCreated, Message
Get-WinEvent -FilterHashtable @{ LogName = 'Microsoft-Windows-CodeIntegrity/Operational'; Id = 3077 } -MaxEvents 5 | Format-List TimeCreated, Message
```

Still nothing? Check that the file is there (antivirus may have removed it) and that your account may run it, which shows as `(RX)`, `(M)` or `(F)` beside your name or a group you're in:

```powershell
icacls "$HOME\Downloads\DataExporter.exe"
```

Send IT what you found and a screenshot of the message.

## Permissions on the test server

The account the app uses to read the test server needs read-only access to the source database, and no server-level roles:

| Permission | Why |
|---|---|
| `CONNECT` (comes with the database user) | Open the database |
| `VIEW DEFINITION` on the database | Read the schema |
| `SELECT` on the tables you copy (`db_datareader` is simplest) | Copy the rows |

A DBA can set it up with:

```sql
USE [master];
CREATE LOGIN [dataexporter_reader] WITH PASSWORD = '<strong password>';
-- or, for Windows authentication: CREATE LOGIN [DOMAIN\GroupName] FROM WINDOWS;

USE [YourDatabase];
CREATE USER [dataexporter_reader] FOR LOGIN [dataexporter_reader];
GRANT VIEW DEFINITION TO [dataexporter_reader];
ALTER ROLE db_datareader ADD MEMBER [dataexporter_reader];
-- or, for tighter access, instead of db_datareader: GRANT SELECT ON SCHEMA::dbo TO [dataexporter_reader];
```

> **Masked columns:** without `UNMASK`, the refresh succeeds but copies the masked values (such as `xxxx`). Granting it copies the real data to laptops, so decide that with whoever owns the data.

Your laptop must be able to reach the server's TCP port (1433 by default). A named instance without a port also needs UDP 1434.

## Releases

Every push to `main` runs the unit tests on GitHub, builds `DataExporter.msi` and `DataExporter.exe` for 64-bit Windows, checks that the MSI installs, and publishes both on the repository's Releases page (`.github/workflows/release.yml`). If a test or the install check fails, nothing is published.

Each release adds one to the patch number of the last one: `v0.1.0`, `v0.1.1` and so on. To start a new line, such as 0.2, change `version` in `src-tauri/Cargo.toml` to `0.2.0`; the patch number written there is ignored. Neither file is signed; see [If Windows blocks the app](#if-windows-blocks-the-app).

## Working on it

```sh
make help     # list every task
make setup    # install what you need, including the tools for the Windows build
make dev      # run the app
make test     # frontend and Rust unit tests
make windows  # build dist-windows/DataExporter.exe from a Mac
```

- [CLAUDE.md](CLAUDE.md): how the code is organised, and the design rules
- [docker/README.md](docker/README.md): the two test servers and the integration tests
- [docs/windows-checklist.md](docs/windows-checklist.md): checks to do by hand on Windows

Saved setups (encrypted), table selections the last 20 run logs and the app log (`logs/app.log`) are in `~/.dataexporter`.
