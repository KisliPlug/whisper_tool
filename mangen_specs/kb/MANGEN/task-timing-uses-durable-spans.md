---
{
  "createdAt": "2026-06-08T15:34:15.213Z",
  "group": "MANGEN",
  "id": "9ae2bbbf-1a4c-4ea2-94fc-e6fef8637e80",
  "tags": [
    "tasks timing"
  ],
  "title": "Task timing uses durable spans",
  "type": "decision",
  "updatedAt": "2026-06-08T15:34:15.213Z"
}
---
Use an append-only task_stage_spans model for per-card stage history rather than accumulated counters. Close the old span and open a new one only when the derived stage changes; compute current elapsed on read so /api/tasks polling does not write to SQLite. Related: [[Terminal request summaries drive waiting stages]].