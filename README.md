# DataExporter

A desktop app that rebuilds your local SQL Server database from a shared test server: tables, views, procedures, functions and the rows of the tables you tick.

> **Warning:** every refresh **deletes the local destination database** and creates it again. Anything you changed there is lost. The app asks you to type the database name first.

Objects that can't be created locally, such as views that use a linked server, are skipped and listed at the end.

## What you need

- A local SQL Server with TCP/IP enabled
- Microsoft's `sqlpackage` (the app shows how to install it if it's missing)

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

Every push to `main` runs the unit tests on GitHub, builds `DataExporter.exe` for 64-bit Windows and publishes it on the repository's Releases page (`.github/workflows/release.yml`). If a test fails, nothing is published.

Each release adds one to the patch number of the last one: `v0.1.0`, `v0.1.1` and so on. To start a new line, such as 0.2, change `version` in `src-tauri/Cargo.toml` to `0.2.0`; the patch number written there is ignored. The exe isn't signed, so Windows may warn about it or block it.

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

Saved setups (encrypted), table selections and the last 20 run logs are in `~/.dataexporter`.
