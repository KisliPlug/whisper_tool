---
{
  "createdAt": "2026-06-07T10:19:33.468Z",
  "group": "MANGEN",
  "id": "24a9ee0b-1008-4315-a448-ad95554c8290",
  "tags": [
    "epic executor kanban"
  ],
  "title": "Epic Executor Model",
  "type": "decision",
  "updatedAt": "2026-06-07T10:19:33.468Z"
}
---
# Epic FORCE executor model

When an operator dispatches an epic with **FORCE**, the "Executor for generated tasks" selector in the Add-epic dialog controls what runs each generated task. It is encoded as a single string end-to-end (dialog -> POST /api/tasks/epic -> `epic_dispatches.executor` column):

- `""` (default) - a fresh auto-created terminal per task (today's behavior; Claude fallback via [[Worker agent safety]]).
- `agent:claude|codex|gemini` - a fresh terminal of that type per task.
- `terminal:<id>` - funnel ALL the epic's tasks onto one EXISTING terminal; they queue and run serially via the serialized executor queue ([[Executor Queue And Watchdog]]) and that terminal is NEVER auto-deleted.

The choice is **authoritative server-side**: `createTaskForSession` resolves the executor with precedence **explicit create flag (`mangen-task-create --agent`/`--assign`) > `epic_dispatches` recorded choice > default**, so correctness does not depend on the breakdown agent remembering a flag. `parseEpicExecutor`/`normalizeExecutorTarget` (in server/terminal-manager.ts) decode it; `autoExecuteTask` applies it. The deps-unmet hold persists the ENCODED target in `auto_agent` (see [[GroupTask Fields]]) so `promoteDependents` reuses the exact same executor (including a terminal: reuse target). See [[Epics And Dependencies]].

## Auto-terminal lifecycle rule

An auto-created executor terminal (`auto_terminal=1`) is deleted on task approval ONLY when it has **no remaining non-done tasks** (`tasksForTerminal(id).length === 0`, which excludes the just-approved done task). Previously it was deleted the instant ONE task was approved, stranding any queued tasks (they pointed at a deleted terminal and never ran). A reused existing terminal has `auto_terminal=0` and is never auto-deleted. Decision helper: `shouldDeleteAutoTerminalOnApprove`. Defensively, `delete()` now detaches any non-done task still assigned to a removed terminal (clears assignment, back to assigned/pending) so tasks never silently strand.