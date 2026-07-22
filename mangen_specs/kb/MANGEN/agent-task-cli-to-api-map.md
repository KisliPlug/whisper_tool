---
{
  "createdAt": "2026-06-06T19:28:54.746Z",
  "group": "MANGEN",
  "id": "f28797df-73c5-4afa-982f-ba3794fbd644",
  "tags": [
    "api",
    "board"
  ],
  "title": "Agent Task CLI To API Map",
  "type": "howto",
  "updatedAt": "2026-06-06T19:28:54.746Z"
}
---
The PowerShell helpers in mangen_web/scripts/ are the agent interface to the board. Each reads $MANGEN_SESSION_ID / $MANGEN_WEB_URL and hits one endpoint:
- mangen-task-create -> POST /api/sessions/:id/task-create
- mangen-task-update -> PUT /api/tasks/:id  (push elaborated spec / retitle)
- mangen-task-note   -> POST /api/sessions/:id/task-note  (decision on the active card)
- mangen-task-diff   -> POST /api/sessions/:id/task-diff  (moves the card to review)
- mangen-task-deps   -> GET /api/tasks/:id  (inspect finished dependencies)
- mangen-task-review -> POST /api/sessions/:id/task-review  (approve / reject)
- mangen-task-resolve-> POST /api/sessions/:id/resolve-comment
- mangen-kb          -> /api/kb*

See [[Group Knowledge Base How It Works]], [[Task Lifecycle]], [[Task Review And Rework Loop]].