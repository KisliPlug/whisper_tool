---
{
  "createdAt": "2026-06-07T13:08:25.896Z",
  "group": "MANGEN",
  "id": "697a2f08-1eb6-495f-b732-2ea1a6a85d0c",
  "tags": [
    "task-store persistence"
  ],
  "title": "TerminalSqliteStore: deleteTask orphans task_notes & task_diffs (no FK cascade)",
  "type": "gotcha",
  "updatedAt": "2026-06-07T13:08:25.896Z"
}
---
In mangen_web/server/terminal-store.ts the schema sets PRAGMA foreign_keys = ON, BUT the task_notes and task_diffs tables declare NO FOREIGN KEY to group_tasks(id) -- task_id is a plain column. So deleteTask() (a bare DELETE FROM group_tasks WHERE id=?) does NOT cascade: the deleted task's notes (decision history / comments) and its stored diff row REMAIN as orphans in the db forever. This is durable, current behavior. Implications: (1) over time deleted-task notes/diffs accumulate (minor bloat -- see [[DB bloat: sessions sqlite hit 30GB]] for the broader cleanup story); (2) reusing a task id would surface stale notes (ids are randomUUID so unlikely). If you add ON DELETE CASCADE (declare the FK + recreate the tables, since SQLite can't add FKs via ALTER), update the characterization test that locks this in: tests/store/persistence.test.ts 'deleting a task does NOT cascade its notes/diff'. Other durable facts about this store: group_tasks' newer columns (lane, touches, awaiting_rework, reviewing, rework_round_count, review_blocked) are NOT in the base CREATE TABLE -- they are added by idempotent ALTER TABLE migrations that run on every open(); listTasks orders by created_at ASC; updateTask stamps a fresh updatedAt; setTaskDiff is an upsert keyed on task_id (latest wins); the store points at MANGEN_TERMINAL_DB and createTask throws (never a phantom success) when the db failed to open.