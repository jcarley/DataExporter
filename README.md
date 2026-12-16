# DataExporter

A desktop app that rebuilds your local SQL Server database from a shared test server: tables, views, procedures, functions and the rows of the tables you tick.

> **Warning:** every refresh **deletes the local destination database** and creates it again. Anything you changed there is lost. The app asks you to type the database name first.

Objects that can't be created locally, such as views that use a linked server, are skipped and listed at the end.

## What you need

- A local SQL Server with TCP/IP enabled
- Microsoft's `sqlpackage` (the app shows how to install it if it's missing)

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

Saved connections (encrypted), table selections and the last 20 run logs are in `~/.dataexporter`.
