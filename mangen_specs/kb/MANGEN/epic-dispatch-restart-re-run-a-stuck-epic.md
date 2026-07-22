---
{
  "createdAt": "2026-06-08T10:16:09.466Z",
  "group": "MANGEN",
  "id": "d8b516de-9dec-4ccc-b550-675ad3e7ec12",
  "tags": [
    "board epic decision"
  ],
  "title": "Epic Dispatch Restart (re-run a stuck epic)",
  "type": "decision",
  "updatedAt": "2026-06-08T10:16:09.466Z"
}
---
An epic dispatch (Add epic / FORCE epic) injects the goal prompt into a terminal whose agent then breaks it into board tasks (tagged with the epic name). If that agent/terminal dies before creating tasks, the epic strip showed only a "dismiss" (x) button — the epic was stranded with "0 tasks created" and no way to re-run.

Fix: the epic strip now has a "Restart" button. Server flow:
- POST /api/tasks/epics/<id>  -> TerminalManager.restartEpicDispatch(id)
- It re-injects the ORIGINAL goal via buildEpicPrompt into the owning terminal. If that terminal is still running+live it injects immediately; if its agent process is gone it calls restart() to respawn the pty first, then injects after the agent TUI boots (8s delay, same pattern as restartAndResume).
- DELETE on the same path still dismisses (x button). GET lists.

KEY ENABLER: the goal + FORCE flag are now PERSISTED on the epic_dispatches row (new columns goal TEXT, force INTEGER). Before this, only name/terminalId/executor/status were stored, so restart was impossible — the prompt only ever existed inside the (now dead) terminal.

GOTCHA — legacy rows: any epic_dispatch created BEFORE this change has goal="" (NULL). restartEpicDispatch throws and the Restart button is DISABLED for those rows (tooltip: "re-add it via Add epic"). There is no way to auto-recover a pre-existing stuck epic's goal — the user must dismiss + re-add it once; from then on it is restartable.

See [[Epic FORCE Executor Selection And Auto-Terminal Lifecycle]]. createEpicDispatch signature gained (goal, force) BEFORE the trailing `now` param — any positional caller passing `now` must be updated (it broke terminal-store.test.ts's latest-wins test).