# Named setups: design

Approved 2026-12-16. Replaces "Saved settings" in `2026-12-14-local-refresh-design.md`.

**Why:** settings were saved only after a successful refresh, so a failed run followed by closing the app lost everything typed in.

**What:** a setup is a name, both connections and the unticked tables. The user saves one with a button, at any time, and picks it from a list later.

## Approaches

- Ticks shared by source database, as before: least work, but two setups for one database can't differ.
- **Ticks inside each setup (user's choice):** "Orders full" and "Orders without audit" can both exist.

## Behaviour

- A bar above the connection cards: setup picker (with "New setup"), state ("Unsaved changes" or "Saved"), Delete, Save as, Save. Locked during a refresh.
- Saving needs no working connection. If the table list isn't loaded, the setup's existing ticks are kept.
- Switching with unsaved changes, and deleting, ask first.
- Nothing is saved automatically any more: a one-off change must not overwrite a named setup (user decision).
- The first save asks for the encryption password; one password covers all setups.
- Unlocking opens the setup saved last.
- Save stays off until the startup check knows whether a saved file exists, so it can't overwrite one unread.

## Storage

- `connections.enc`: an encrypted list of setups, most recently saved first. The old single-connection format is read as one setup named after its source database, with its ticks from `selections.json`. Older versions of the app can't read the new format.
- `selections.json`: unchanged, and written on every save. It supplies the ticks when a source is typed in by hand, and survives Start fresh, so a forgotten password still doesn't cost the table selections.

## Left out

Rename (Save as, then Delete) and sharing setups between people.
