---
{
  "createdAt": "2026-06-06T19:28:54.739Z",
  "group": "MANGEN",
  "id": "a762c80c-dc0d-4fce-a599-511c15fc1ca1",
  "tags": [
    "board"
  ],
  "title": "Executor Queue And Watchdog",
  "type": "reference",
  "updatedAt": "2026-06-06T19:28:54.739Z"
}
---
Serialized execution: at most one in_progress card per terminal. The executor queue order is `awaitingRework DESC, createdAt ASC` (rework first, then FIFO); cards with unmet dependsOn are skipped and stay pending. The review queue allows one active review per reviewer.

Watchdog (startTaskWatchdog, every 10s): if a terminal with an active card produces no output for ~60s, it re-nudges the agent (up to 3 auto-nudges, 90s cooldown). The operator can nudge manually via POST /api/tasks/:id/nudge. The nudge text is the same "Continue MANGEN task ... attach mangen-task-diff" prompt.

See [[Task Lifecycle]], [[Kanban Statuses]].