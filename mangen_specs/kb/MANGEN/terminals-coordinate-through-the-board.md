---
{
  "createdAt": "2026-06-06T19:28:54.719Z",
  "group": "MANGEN",
  "id": "bc22e7c7-2667-47ec-9f50-db16b995e9ec",
  "tags": [
    "board",
    "arch"
  ],
  "title": "Terminals Coordinate Through The Board",
  "type": "decision",
  "updatedAt": "2026-06-06T19:28:54.719Z"
}
---
Terminals do NOT message each other directly. All cross-terminal coordination flows through shared task state in the web server - the kanban board is the message bus:

1. An agent calls a mangen-* CLI helper (it reads $MANGEN_SESSION_ID / $MANGEN_WEB_URL) which POSTs to a /api/sessions/:id/* endpoint.
2. The web server mutates durable state (a task status, a KB note, a diff).
3. That state change may dispatch work into ANOTHER terminal - e.g. attaching a diff moves a task to review, which injects a review prompt into the reviewer terminal via injectAndStart (paste text, then a separate Enter keystroke).

So "terminals talking to each other" really means: agent -> web API -> shared task state -> web server injects a prompt into another agent stdin. The Python broker (/jrpc) is a separate, optional chat-style channel.

See [[Task Lifecycle]], [[Session Identity And Groups]], [[Terminal IO Path]].