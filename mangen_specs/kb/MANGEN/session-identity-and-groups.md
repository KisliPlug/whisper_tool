---
{
  "createdAt": "2026-06-06T19:28:54.723Z",
  "group": "MANGEN",
  "id": "7f21c762-2161-4b88-81d0-2453f8d2cc97",
  "tags": [
    "api",
    "arch"
  ],
  "title": "Session Identity And Groups",
  "type": "reference",
  "updatedAt": "2026-06-06T19:28:54.723Z"
}
---
Every terminal has a UUID. Agent-mode terminals also get MANGEN_SESSION_ID so their CLI calls can be attributed and routed back.

Every session belongs to a named GROUP (an area / project). Tasks, the knowledge base, prompts, and epic dispatches are ALL scoped to a group. The group outlives any single terminal: close every terminal and the group tasks + KB remain for the next terminal to pick up. `mangen-kb area` prints the current group.

See [[Terminals Coordinate Through The Board]], [[Group Knowledge Base How It Works]].