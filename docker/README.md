# Integration-test SQL Server pair

Two SQL Server 2022 containers (amd64, emulated on Apple Silicon): a seeded
source on `localhost,14331` and an empty destination on `localhost,14332`.
Login `sa` / `DataExporter#2026`, trust the server certificate.

One-time on the Mac: `dotnet tool install -g microsoft.sqlpackage`
(with only a newer .NET installed, run sqlpackage with `DOTNET_ROLL_FORWARD=Major`, and `DOTNET_ROOT` set if .NET came from Homebrew).

```sh
docker compose -f docker/compose.yml up -d        # start both; the seed service re-runs on every `up`, resetting SeedDb
docker compose -f docker/compose.yml run --rm seed # re-seed the source (idempotent)
docker compose -f docker/compose.yml down         # stop (add -v to drop data)

export DX_SOURCE=localhost,14331 DX_DEST=localhost,14332 DX_PASSWORD='DataExporter#2026'
# single-threaded: the refresh tests share SeedLocal
cd src-tauri && cargo test --test integration -- --ignored --test-threads=1
```

Or, from the repo root: `DX_PASSWORD='DataExporter#2026' make test-integration` (sets the other variables and uses the repo-local sqlpackage in `.superpowers/tools` if present).

First start pulls ~1.5 GB and takes a minute or two under emulation.
`SeedDb` holds Customer (1,000 rows, ids 1000..3997, step 3), `[Order Lines]` (5,000),
AuditLog (2,000), Invoice (100; computed + rowversion), sequence `InvoiceNo`,
trigger `trg_Customer_Audit`, linked server `REMOTE` (loopback to the source)
with views `RemoteCustomers` / `RemoteCustomerCount`, procs `GetCustomer` and `RemoteCustomerProc` (the latter references REMOTE) and
function `Fullname`.
