---
{
  "createdAt": "2026-06-08T10:29:26.018Z",
  "group": "MANGEN",
  "id": "f1090a8f-d409-4d32-bb47-123f21f402d3",
  "tags": [
    "tasks recovery gotcha auto-terminal"
  ],
  "title": "Stale auto terminal replacement policy",
  "type": "gotcha",
  "updatedAt": "2026-06-08T10:29:26.018Z"
}
---
Gotcha for task recovery: autoTerminal=true means the executor was board-owned infrastructure, so if the executor session is missing and dependencies are met, recover by clearing the stale owner and creating a replacement auto terminal. Manual missing executors still require No executor attention. Backlog reset must clear autoTerminal, autoPending, autoAgent, awaitingRework, awaitingElaboration, and reviewing so dragging back uses the default worker path. Related: [[Auto-pending task without executor can be valid]].