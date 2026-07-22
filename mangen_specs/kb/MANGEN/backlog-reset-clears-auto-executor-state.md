---
{
  "createdAt": "2026-06-08T17:42:30.289Z",
  "group": "MANGEN",
  "id": "5818edd0-eca7-4a54-a868-4761ed560529",
  "tags": [
    "mangen-web tasks reset"
  ],
  "title": "Backlog Reset Clears Auto Executor State",
  "type": "decision",
  "updatedAt": "2026-06-08T17:42:30.289Z"
}
---
Returning a task to Backlog through PUT /api/tasks/:id with status=backlog and assignedTerminalId=null is the centralized reset path in TerminalManager.updateTask(). It clears assignedTerminalId, autoTerminal, autoPending, autoAgent, awaitingRework, awaitingElaboration, reviewing, runtime attention, reviewBlocked, and frozen rework counts while preserving title/body/dependsOn/lane/touches/epic/requiresUserReview. This keeps a later drag or Force dispatch from reusing stale executor ownership. See [[Auto-Pending Tasks Are Validly Unassigned]].