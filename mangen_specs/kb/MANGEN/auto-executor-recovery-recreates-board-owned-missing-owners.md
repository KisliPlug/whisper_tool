---
{
  "createdAt": "2026-06-08T18:01:57.892Z",
  "group": "MANGEN",
  "id": "c34411fc-6f00-4f10-a261-1e6bab7a0ddf",
  "tags": [
    "mangen_web recovery auto-terminal"
  ],
  "title": "Auto Executor Recovery Recreates Board-Owned Missing Owners",
  "type": "decision",
  "updatedAt": "2026-06-08T18:01:57.892Z"
}
---
In TerminalManager, planTaskRecovery treats assigned autoPending tasks with unmet deps and no executor as ok so the board keeps the queued dep badge without attention. When an assigned or in_progress executor is missing and autoTerminal or autoPending is true with deps satisfied, the watchdog clears attention, clears stale assignedTerminalId, preserves a live reviewer, spawns replacement through spawnAutoTerminalForTask, and dispatches through the serialized executor queue. autoAgent stores the recoverable agent target; if absent, replacement falls back to the group template/default agent. Manual missing executors and review owners still raise attention. Related: [[Backlog Reset Clears Executor Pipeline State]].