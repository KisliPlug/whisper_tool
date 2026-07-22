---
{
  "createdAt": "2026-06-06T19:28:54.736Z",
  "group": "MANGEN",
  "id": "5600147c-bbbe-493d-abff-5dde1db30fd1",
  "tags": [
    "board"
  ],
  "title": "Task Review And Rework Loop",
  "type": "reference",
  "updatedAt": "2026-06-06T19:39:16.379Z"
}
---
Attaching a diff is the executor "I am done" signal. The reviewer (reviewerTerminalId) gets a review prompt:
- approve -> status=done.
- reject "reason" -> status back to assigned with awaitingRework=true.

On rework the executor gets a prompt and must re-work, then run mangen-task-diff again to re-enter review. Loop until approved.

IMPORTANT note-vs-comment behavior (verified in code):
- The reject REASON is stored as a kind=note entry (reviewTask -> addTaskNote, default kind=note in terminal-store.ts). It is decision history.
- The rework prompt only lists UNRESOLVED kind=comment notes (dispatchNextExecutorTask filters kind==="comment" && !resolved, terminal-manager.ts ~1115).
- Therefore a reviewer --reject reason is recorded but NOT echoed into the rework prompt. The comments the executor is told to address come from the board Comment action (POST /api/tasks/:id/comment, kind=comment), marked done with mangen-task-resolve <taskId> <commentId>.

See [[Reject Reason Is A Note, Not A Comment]], [[Task Lifecycle]], [[Agent Task CLI To API Map]].