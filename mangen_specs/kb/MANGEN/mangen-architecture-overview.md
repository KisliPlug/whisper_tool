---
{
  "createdAt": "2026-06-06T19:28:54.695Z",
  "group": "MANGEN",
  "id": "3d4e029c-6ddb-409f-b2ee-7438218e8d52",
  "tags": [
    "arch",
    "index"
  ],
  "title": "MANGEN Architecture Overview",
  "type": "reference",
  "updatedAt": "2026-06-06T19:28:54.695Z"
}
---
MANGEN is a browser-based control surface for fleets of AI agents (Claude Code, Codex, plain shells), each running in a real PTY. The operator drives them from a web UI and hands them work through a per-group kanban board.

Start here and follow the links:
- [[Process Topology]] - the three processes.
- [[Terminal IO Path]] and [[Terminals Coordinate Through The Board]] - how terminals communicate.
- [[Kanban Statuses]], [[GroupTask Fields]], [[Task Lifecycle]] - how work flows.
- [[Agent Task CLI To API Map]] - the agent commands.
- [[Group Knowledge Base How It Works]] - this KB.

Acceptance criterion (set during review 2026-06-06): this KB must stay POPULATED so that any question about how the system works - interaction, workflow, lifecycle - is answerable here, not only in code. The prose companion is docs/project-map.md.