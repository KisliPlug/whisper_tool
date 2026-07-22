---
{
  "createdAt": "2026-06-06T19:28:54.754Z",
  "group": "MANGEN",
  "id": "4fc9278d-97bd-47ea-af80-debde9adefe5",
  "tags": [
    "db"
  ],
  "title": "Persistence Lives In One SQLite DB",
  "type": "reference",
  "updatedAt": "2026-06-06T19:28:54.754Z"
}
---
Almost all durable state is in ~/Documents/records/mangen-web-terminal-sessions.sqlite (override with MANGEN_TERMINAL_DB): sessions, output chunks, artifacts, diagnostics, agent memory, group_tasks, task_notes, task_diffs, group_knowledge, prompt_templates, epic_dispatches. Writes are debounced (~2s). The broker keeps its own DB at ~/Documents/records/agent_hub.db.

Gotcha: a server restart once wiped task bodies through a false-success path when the db handle was null - specs were saved on disk under mangen_specs as a backstop.

See [[Process Topology]].