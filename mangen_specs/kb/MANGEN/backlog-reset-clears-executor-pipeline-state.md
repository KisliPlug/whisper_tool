---
{
  "createdAt": "2026-06-08T18:01:57.900Z",
  "group": "MANGEN",
  "id": "9bec71c0-db65-4734-9c0a-6bb9bbf43493",
  "tags": [
    "mangen_web backlog recovery"
  ],
  "title": "Backlog Reset Clears Executor Pipeline State",
  "type": "decision",
  "updatedAt": "2026-06-08T18:01:57.900Z"
}
---
PUT /api/tasks/:id with status=backlog and assignedTerminalId=null is the single reset path for Backlog, attention To backlog, drag, and bulk backlog flows. TerminalManager.updateTask applies resetTaskToBacklogFields: clears assignedTerminalId, autoTerminal, autoPending, autoAgent, awaitingRework, awaitingElaboration, reviewing, runtime attention, and frozen reviewBlocked/rework count, while preserving title/body/deps/lane/touches/epic/requiresUserReview and a live reviewer unless the reviewer is the same missing executor. This removes hidden stale ownership so a later Backlog to Assigned move can autoExecute from a fresh state. Related: [[Auto Executor Recovery Recreates Board-Owned Missing Owners]].