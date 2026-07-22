---
{
  "createdAt": "2026-06-06T19:28:54.743Z",
  "group": "MANGEN",
  "id": "08508fdf-c960-4234-b467-6f6c4c4a4e59",
  "tags": [
    "board"
  ],
  "title": "Epics And Dependencies",
  "type": "reference",
  "updatedAt": "2026-06-06T19:28:54.743Z"
}
---
Epic (POST /api/tasks/epic): the operator gives a goal; an agent investigates the repo and creates task cards with mangen-task-create --epic, each with its own spec, --lane, --touches, and --depends-on. An epic_dispatches row shows the breakdown as "Ordered" on the board.

Dependencies form a DAG via dependsOn[]. A dependent stays blocked until every prerequisite is done; then promoteDependents auto-executes it (if autoPending). An agent inspects finished prerequisites with mangen-task-deps.

Lanes: same lane serializes tasks on one worker; different lanes run in parallel (their touches must be disjoint).

See [[GroupTask Fields]], [[Task Lifecycle]].