# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Purpose

Export the DDL and data for every artifact in a SQL Server database (tables, views, procedures, functions, etc.), then import them into another SQL Server database.

## Project state

Working Tauri 2 + React 19 app: refreshes a local SQL Server database from a test server (sqlpackage extracts the schema, the app runs the generated script batch by batch and lists skipped objects, tiberius bulk-copies data, four tables at once, keeping identity values, sequences are restarted; tables with xml or image columns and values over 64 KB fall back to row-by-row inserts). Every run writes a scrubbed log to `~/.dataexporter/logs/refresh-*.log` (newest 20 kept). Startup, every command's start and result, and panics go to `~/.dataexporter/logs/app.log` (`applog.rs`, through the `log` crate; never log command arguments, they hold passwords). Named setups (both connections and the unticked tables) are saved by the user, encrypted, in `~/.dataexporter/connections.enc`; the last selection per source database is also in plain `selections.json`. Design: `docs/superpowers/specs/2026-12-14-local-refresh-design.md` and `2026-12-16-named-setups-design.md`. Windows-only paths are verified by hand with `docs/windows-checklist.md`.

The frontend stack and design below are carried over from the sibling project `../hideaway`. When unsure how something should be wired, check how hideaway does it (`package.json`, `vite.config.ts`, `vitest.config.ts`, `src/index.css`, `src/theme/`, `src/test/`), but do not copy its `.claude/` folder or its feature workflow; this project plans and specs work differently.

## Commands

```sh
make help                   # Makefile wraps the common tasks: setup, dev, build, windows (cross-compile dist-windows/DataExporter.exe from the Mac), test, test-integration
npm install                 # install frontend deps + Tauri CLI
npm run tauri dev           # run the desktop app (starts Vite on :1420 via beforeDevCommand)
npm run tauri build         # production bundle (runs `npm run build` first)
npm run build               # frontend only: tsc type-check + vite build -> dist/
npm run dev                 # frontend only in a browser (Tauri `invoke` calls will fail)

# Rust side (run from src-tauri/)
cargo check
cargo clippy
cargo test
cargo test <test_name>      # single test

# Integration tests (need the Docker SQL Servers and sqlpackage; see docker/README.md)
DX_SOURCE=localhost,14331 DX_DEST=localhost,14332 DX_PASSWORD=<pw> cargo test --test integration -- --ignored --test-threads=1
```

Releases: every push to `main` runs `.github/workflows/release.yml` (unit tests, Windows exe and MSI build, MSI install check, GitHub release). The app version lives only in `src-tauri/Cargo.toml`; CI takes major.minor from it and works out the patch from the release tags.

Frontend tests: `npm test` (`vitest run`) and `npm run test:watch`. No linter is configured.

## Architecture

- `src/` — React frontend. Calls Rust via `invoke("<command>", { args })` from `@tauri-apps/api/core`.
- `src-tauri/src/lib.rs` — declares the modules (applog, error, model, guard, settings, sqlpackage, script, db, refresh, runlog, commands) and `run()`. Backend commands are `#[tauri::command]` fns in `commands.rs`, registered in `tauri::generate_handler![...]` inside `run()`. `main.rs` only calls `run()`; keep it that way (mobile entry point depends on it).
- `src-tauri/capabilities/default.json` — permissions granted to the `main` window. Adding a Tauri plugin (fs, dialog, etc.) requires: the Cargo crate, the npm package, `.plugin(...)` in `run()`, and its permission here.
- `src-tauri/tauri.conf.json` — app identifier `com.compeer.dataexporter`; dev URL is fixed at port 1420 (`strictPort`), so a port conflict fails `tauri dev` rather than picking another port.
- Rust edition 2024; release profile uses LTO, `panic = "abort"`, and strip.

## Frontend technology stack

Match hideaway's choices and versions unless there is a reason not to:

- **UI:** React 19, TypeScript, Vite.
- **Routing:** React Router (`react-router`) with `HashRouter` (works with Tauri's custom-protocol URLs).
- **State:** Zustand stores in `src/stores/`.
- **Components:** Flowbite React (`flowbite-react`), themed to the design tokens below rather than its defaults.
- **Styling:** Tailwind CSS v4, configured CSS-first: no `tailwind.config.js`. `src/index.css` imports `tailwindcss` and `flowbite-react/plugin/tailwindcss`, and `@source`s `../.flowbite-react/class-list.json` (written by the `flowbite-react/plugin/vite` plugin; gitignore it). The `@tailwindcss/vite` plugin compiles it. Change Flowbite settings in `.flowbite-react/config.json`, never the generated `.flowbite-react/init.tsx`; mount `<ThemeInit />` from it in `src/main.tsx`.
- **Icons:** `lucide-react`, pinned to an exact version. Icons are `aria-hidden` and sized and coloured with classes only.
- **Fonts:** Geist and Geist Mono, bundled via `@fontsource-variable/geist` and `@fontsource-variable/geist-mono` (a strict CSP blocks Google Fonts).
- **Tests:** Vitest + Testing Library (`@testing-library/react`, `user-event`, `jest-dom`) on jsdom. Keep `vitest.config.ts` separate from `vite.config.ts` so tests run without the Flowbite plugin (it writes files), Tailwind or Tauri dev-server settings.
- **IPC seam:** put every `invoke` call in a small client module under `src/lib/` so tests can mock one module instead of Tauri.
- **CSP:** Follow hideaway's strict policy (`script-src 'self'`, `style-src 'self'`, `connect-src ipc: http://ipc.localhost`, no `unsafe-eval`), with a `devCsp` that adds `'unsafe-inline'` and `ws://localhost:1420` for Vite HMR. So: no inline scripts and no `style` attributes in components.

## User interface design

The visual direction is hideaway's **Clean slate**: a calm, light, information-dense desktop dashboard with white surfaces, hairline borders and a single cobalt accent. Do not invent a new theme, font or accent colour for a feature.

Colour tokens are defined once as Tailwind v4 `@theme` variables in `src/index.css` (the only file under `src/` allowed to contain hex values); components use the token classes:

| Token | Hex | Use |
|---|---|---|
| paper | `#FFFFFF` | page and card surfaces |
| sidebar | `#FAFAFB` | side menu background |
| fog | `#F6F7F9` | table group headers, search field, subtle fills |
| border | `#E7E8EC` | every hairline border and divider |
| ink | `#1C1D22` | body text and headings |
| muted | `#666975` | secondary text, column headings, menu icons |
| primary | `#2D5BFF` | primary buttons, active tab underline, focus ring, links |
| primary-soft | `#EDF1FF` | active menu item and selected states; text on it is primary-strong `#2442B8` |
| danger / danger-soft | `#B42318` / `#FDF0F0` | errors, destructive actions |
| warning / warning-soft | `#8A5D00` / `#FDF4E3` | warnings |
| success / success-soft | `#176B37` / `#EAF6EE` | success states |

Point Flowbite's numbered `--gray-*` and `--primary-*` scales at these tokens in an unlayered `:root` block after the Flowbite import (see hideaway's `src/index.css`). The app is light-only.

- **Typography:** Geist for the interface; Geist Mono for identifiers, values, file paths, SQL and code. Body 14px, page titles 26px bold, card titles 15px semibold, code 13px, column headings 12px in sentence case (no uppercase labels).
- **Shape:** 12px corners on cards, tables and panels; 8px on buttons, inputs, menu items and icon tiles. Borders, not shadows, separate surfaces.
- **Shell:** one layout component owns the only `header`, `nav` and `main` (CSS grid, banner → nav → main DOM order); pages render inside it and never add their own. 240px light side menu driven by a single nav-items list, with a route for every entry.
- **Page header:** every page renders one `PageHeader` first: the page's only `h1`, one line of muted description, actions on the right (outline buttons, then one primary button). It takes focus on page change.
- **Cards:** a 32px bordered icon tile, a title and an outline action button in a row, then the content.
- **Tables:** white bordered panel, optional tabs on top (2px primary underline on the active tab), muted 12px column headings, rows split by hairlines, optional groups under a fog header row with name and count.
- **Restraint:** no gradients, decorative backgrounds or glows; one accent colour. Motion only answers a user action, stays short, and is off under `prefers-reduced-motion`. Every control has a visible primary focus ring, and text meets 4.5:1 contrast. Never use colour alone to convey meaning; pair it with a label.
