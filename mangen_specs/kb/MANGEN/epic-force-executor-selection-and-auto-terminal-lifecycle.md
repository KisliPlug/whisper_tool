---
{
  "createdAt": "2026-06-07T07:02:45.108Z",
  "group": "MANGEN",
  "id": "e748217c-a211-454e-9110-e4a1bac1346a",
  "tags": [
    "board",
    "decision",
    "force"
  ],
  "title": "Epic FORCE Executor Selection And Auto-Terminal Lifecycle",
  "type": "decision",
  "updatedAt": "2026-06-07T10:24:17.688Z"
}
---
Decision update (task 10cd994b-fda6-44ea-b343-a83d60bd469e): FORCE-created tasks now dispatch directly through autoExecuteTask with dependency gating. esolveTaskExecutor preserves precedence (--agent/--assign > epic executor > default empty), and that canonical target is stored in epic dispatches and reused via autoAgent in promoteDependents so blocked tasks restart with the same executor later. Default behavior is per-task auto-terminal creation when no explicit terminal is chosen; terminal:<id> reuses one terminal and serializes all that epic's forced tasks; autoTerminal cleanup only happens after ALL non-done work on that terminal is complete. See [[Executor Queue And Watchdog]], [[Task Lifecycle]], [[GroupTask Fields]], [[Terminals Coordinate Through The Board]].