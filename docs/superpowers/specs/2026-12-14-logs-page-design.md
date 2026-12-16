# Logs page

Follows `2026-12-14-large-values-logging-makefile-design.md`. This is a small change, approved in conversation.

## Why

The user wants to read run logs inside the app. The main use is copying a log into a Claude session to diagnose a failed refresh. They also want one click to open the logs folder in File Explorer.

## What

- A **Logs** menu entry below **Refresh**, with its own route and the `ScrollText` icon (a lucide icon).
- A page header titled "Logs", with the description "Logs from your last 20 refresh runs." and an outline button, **Open logs folder**. The button opens `~/.dataexporter/logs` in Explorer or Finder.
- **Two panes:**
  - **Left:** the run list, newest first. Each row shows the run's date and time, read from the file name, and its outcome.
  - **Outcome rules:**
    - The file contains a `Run succeeded` line → "Succeeded".
    - It contains a `Run failed` line → "Failed".
    - Neither → "Unfinished" (the app crashed, or the run is still going).
    - Every outcome is shown as an icon plus a label, never colour alone.
  - **Right:** the selected log in Geist Mono, scrolling, with the file name and a **Copy** button (clipboard).
  - The newest log is selected on open.
- **Empty state:** "No refresh runs logged yet."
- **Errors:** if the logs folder can't be opened, the list can't be read, or the copy fails, the page says so in text.

## Approaches

There was one sensible way:
- List and read through two Rust commands.
- Open the folder from Rust, with the opener plugin's `open_path` on the Rust side.
- Copy with `navigator.clipboard.writeText`.

The frontend opener can only reveal a single file without a broader permission scope, so opening the folder from Rust avoids widening it.

## Constraints

- `read_log(name)` must only accept a bare file name matching `refresh-*.log`. It must refuse anything containing a path separator or `..`, because the frontend must never be able to read files outside the logs folder.
- A missing logs folder means an empty list, not an error.
- All IPC and clipboard calls go in `src/lib/`, following CLAUDE.md, and the Clean slate tokens are used.

## Deleting logs (added 2026-12-16)

Tick logs, or Select all, then Delete, which asks once. Files are removed for good, not sent to the Recycle Bin. The log of a running refresh can't be ticked. A log that can't be deleted stays listed and ticked, with the reason.

## Non-goals

Search, filtering, and live-updating a log while a run is in progress (re-opening the page shows the latest content).

## Left to the builder

- The exact layout widths.
- Whether the outcome is computed in Rust or TypeScript. Rust is preferred, so that listing doesn't send whole files.
