---
{
  "createdAt": "2026-06-06T19:28:54.728Z",
  "group": "MANGEN",
  "id": "656ff2ed-685c-4868-b0a8-993b8d1e8b3f",
  "tags": [
    "board",
    "db"
  ],
  "title": "GroupTask Fields",
  "type": "reference",
  "updatedAt": "2026-06-06T19:28:54.728Z"
}
---
Tasks are stored in SQLite group_tasks (server/terminal-store.ts) and typed in src/tasks.ts. Key fields:
- id, group, title, body (the elaborated Markdown spec); status (see [[Kanban Statuses]]).
- assignedTerminalId (executor); reviewerTerminalId (only terminal allowed to approve -> done; defaults to the executor).
- elaborating / elaborationTerminalId / elaborationQueued (research phase, serialized per terminal); awaitingElaboration (executor held until research done).
- awaitingRework (rejected; re-queued first); reviewing (reviewer actively holding it).
- dependsOn[] (a DAG); autoPending / autoAgent (blocked on deps; auto-start when they clear); autoTerminal (close the spawned terminal on done).
- epic (grouping tag); lane / touches[] (concurrency affinity: same lane serialize, different lanes parallel, touches must be disjoint); hasDiff.

Related rows: task_notes (notes + actionable comments with a resolved flag), task_diffs (one per task), epic_dispatches.

See [[Task Lifecycle]].