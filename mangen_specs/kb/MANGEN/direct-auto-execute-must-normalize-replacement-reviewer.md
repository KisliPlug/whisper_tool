---
{
  "createdAt": "2026-06-08T18:10:39.560Z",
  "group": "MANGEN",
  "id": "d9dc660c-e20e-4780-9762-cbd1df0a6661",
  "tags": [
    "mangen_web recovery gotcha"
  ],
  "title": "Direct Auto Execute Must Normalize Replacement Reviewer",
  "type": "gotcha",
  "updatedAt": "2026-06-08T18:17:29.563Z"
}
---
When autoExecuteTask handles a missing board-owned executor, it must apply the same reviewer-preservation rule as recoverOrphanedTasks before spawnAutoTerminalForTask. Preserve reviewerTerminalId only when it points at an existing different terminal; clear it when it is null, missing, or equals the stale executor so spawnAutoTerminalForTask assigns the fresh replacement worker as reviewer. Regression coverage lives in tests/server/auto-terminal-recovery.rework.test.ts. Related: [[Auto Executor Recovery Recreates Board-Owned Missing Owners]]