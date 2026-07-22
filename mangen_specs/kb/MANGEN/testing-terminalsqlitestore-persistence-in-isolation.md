---
{
  "createdAt": "2026-06-07T10:59:47.054Z",
  "group": "MANGEN",
  "id": "40a12236-d223-4211-b2a0-579f5028e0ae",
  "tags": [
    "task-board testing store"
  ],
  "title": "Testing TerminalSqliteStore persistence in isolation",
  "type": "howto",
  "updatedAt": "2026-06-07T10:59:47.054Z"
}
---
The task/board store (mangen_web/server/terminal-store.ts TerminalSqliteStore) reads its db path from terminalDatabasePath() at CONSTRUCTION time: env MANGEN_TERMINAL_DB, else ~/Documents/records/mangen-web-terminal-sessions.sqlite. To unit-test persistence without touching the real db:

- Set env MANGEN_TERMINAL_DB to a temp file path, then new TerminalSqliteStore().
- Simulate a server restart by opening a SECOND TerminalSqliteStore() over the SAME file (autocommit INSERTs are visible immediately to a fresh connection). The second instance restoring the data is the real proof, since it shares no in-process state. This is the regression behind the "Board store volatility" incident (task bodies were lost on restart when db was null).
- Call the new store.close() (added 2026-06-07) BEFORE deleting the temp dir, or Windows blocks the rm while the file handle is still open.
- To exercise the db-unavailable path, point MANGEN_TERMINAL_DB at a DIRECTORY: DatabaseSync cannot open it as a file, so the store comes up disabled (db === null). createTask then THROWS with a "not persisted" message by design - it must never return a phantom "created" card.

Test lives at tests/store/persistence.test.ts. Vitest only auto-collects structured suites under tests/<area>/ (root-level tests/*.test.ts are legacy tsx, excluded by vitest.config.ts). Run with vitest run on that path. See [[Task Board Coverage Epic Breakdown]].