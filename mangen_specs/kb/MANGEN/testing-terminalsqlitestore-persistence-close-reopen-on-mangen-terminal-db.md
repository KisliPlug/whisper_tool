---
{
  "createdAt": "2026-06-07T11:46:40.519Z",
  "group": "MANGEN",
  "id": "df3c531a-cddc-44e9-92c7-045bcbff7bf8",
  "tags": [
    "store testing"
  ],
  "title": "Testing TerminalSqliteStore persistence (close+reopen on MANGEN_TERMINAL_DB)",
  "type": "howto",
  "updatedAt": "2026-06-07T11:46:40.519Z"
}
---
How to unit-test TerminalSqliteStore (the durable kanban/task store in mangen_web/server/terminal-store.ts) for persistence. Tests live at tests/server/terminal-store.test.ts (Vitest, node env).

KEY TECHNIQUE - simulate a server restart WITHOUT a process: the store reads its db path from env MANGEN_TERMINAL_DB once per instance (terminalDatabasePath() runs in the `dbPath` field initializer at construction). So a "restart" = set MANGEN_TERMINAL_DB to a unique temp file, `new TerminalSqliteStore()`, write, call store.close() (releases the SQLite handle - on Windows an open WAL/shm handle blocks temp-dir cleanup), then `new TerminalSqliteStore()` again on the SAME path and assert the data survived. Use makeTempDir() from tests/helpers and rm(recursive) in afterAll; close() every store in afterEach.

GOTCHAS:
- The store is WAL (PRAGMA journal_mode=WAL). Reopening the same file sees committed data even before an explicit checkpoint, so close()+reopen is enough; no manual checkpoint needed.
- If SQLite fails to load, the constructor sets db=null and SILENTLY degrades: reads return []/null, most writes no-op, but createTask THROWS "Task store unavailable" (deliberate - a silent no-op here is the original [[project_board_volatility]] bug where task bodies vanished on restart and the agent saw false success). A test that createTask returns a real uuid proves the db is actually live, not the no-op fallback.
- JSON columns dependsOn/touches (group_tasks) and tags (group_knowledge) are stored as JSON text and parsed back via parseJsonStringArray; assert arrays round-trip (default []).
- updateTask is tri-state on nullable FKs (assignedTerminalId/reviewerTerminalId/epic/lane/autoAgent): undefined = leave as-is, null = clear. Test both.
- latestEpicDispatchExecutor is latest-wins by created_at; pass explicit increasing ISO timestamps for deterministic ordering (also for listTasks created_at ASC).
- initialize() runs CREATE TABLE IF NOT EXISTS + swallowed ALTER TABLE migrations on EVERY open; reopening a populated db must not throw or drop rows (covered by a 3x-open test).

Covers the [[project_board_volatility]] regression: task body/spec must not be wiped on restart. Test harness conventions: [[project_test_harness]].