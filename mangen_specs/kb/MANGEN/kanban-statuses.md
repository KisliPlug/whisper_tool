---
{
  "createdAt": "2026-06-06T19:28:54.725Z",
  "group": "MANGEN",
  "id": "fe72d04e-2914-4314-a0cd-09e6cc2873b7",
  "tags": [
    "board"
  ],
  "title": "Kanban Statuses",
  "type": "reference",
  "updatedAt": "2026-06-06T19:39:16.397Z"
}
---
A task status is its lane (src/tasks.ts): backlog -> assigned -> in_progress -> review -> done.
- backlog: created, unassigned. Can be elaborated or assigned.
- assigned: queued on an executor terminal, waiting for it to be free.
- in_progress: agent actively executing. ONE per terminal (serialized).
- review: diff attached, queued on the reviewer. One active review per reviewer.
- done: approved, immutable; diff + comments preserved; unblocks dependents.

Transition note: the normal way into review is attaching a diff (mangen-task-diff). But manual review-dispatch (POST /api/tasks/:id/review-dispatch -> dispatchReview, terminal-manager.ts) sets status=review UNCONDITIONALLY from any lane - there is no server-side guard on the source lane, so backlog->review and assigned->review are reachable. The only guarded transition is into done (reviewTask approve only).

Flags (not lanes) ride on cards: elaborating / awaitingElaboration (research phase), awaitingRework (rejected, re-queued FIRST), reviewing.

See [[GroupTask Fields]], [[Task Lifecycle]], [[Reject Reason Is A Note, Not A Comment]].