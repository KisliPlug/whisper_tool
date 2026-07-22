---
{
  "createdAt": "2026-06-06T19:39:16.389Z",
  "group": "MANGEN",
  "id": "361bbb64-35ff-41d5-987b-2b994d6bd5fe",
  "tags": [
    "board"
  ],
  "title": "Reject Reason Is A Note, Not A Comment",
  "type": "gotcha",
  "updatedAt": "2026-06-06T19:39:16.389Z"
}
---
Gotcha (MANGEN board). When a reviewer runs mangen-task-review --reject "reason", the reason is saved via addTaskNote with the DEFAULT kind=note (terminal-store.ts:865, called from reviewTask in terminal-manager.ts:1452). But the rework prompt built in dispatchNextExecutorTask (terminal-manager.ts:1115) only includes notes where kind==="comment" && !resolved.

Consequence: the executor reworking the card never sees the reviewer reject reason in its injected prompt - only human-added board comments (kind=comment, via POST /api/tasks/:id/comment) appear there. This is arguably a bug: a --reject reason silently does not reach the executor.

Workaround until fixed: reviewers who want the executor to act on specific points should add them as board COMMENTS, not rely on the --reject reason text.

See [[Task Review And Rework Loop]], [[GroupTask Fields]].