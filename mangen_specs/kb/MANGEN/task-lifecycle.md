---
{
  "createdAt": "2026-06-06T19:28:54.731Z",
  "group": "MANGEN",
  "id": "4bac51e1-cefe-479f-854e-7709f96c8df7",
  "tags": [
    "board"
  ],
  "title": "Task Lifecycle",
  "type": "reference",
  "updatedAt": "2026-06-06T19:28:54.731Z"
}
---
End-to-end flow of one task:
1. Create - POST /api/tasks (board) or mangen-task-create (agent, used in epic breakdowns). Lands in backlog.
2. Elaborate (optional) - hand the card to a researcher (/elaborate); it studies the repo and writes a full spec back with mangen-task-update --body-file. Serialized per terminal.
3. Assign - /assign queues the card on an executor (status=assigned); the executor also becomes the default reviewer.
4. Dispatch - when the executor is free and dependsOn are all done, dispatchNextExecutorTask sets in_progress and injects the spec (rework cards first, then oldest). One active task per terminal.
5. Execute - the agent works, then signals completion by attaching a diff: mangen-task-diff (diffs the merge-base with origin/main against the WORKING TREE).
6. Review - attaching the diff auto-moves the card to review and dispatches the reviewer; reviewer runs mangen-task-review --approve | --reject.
7. Rework (if rejected) - see [[Task Review And Rework Loop]].
8. Done - on approval the card is immutable; autoTerminal is closed; promoteDependents auto-starts unblocked dependents.

See [[Executor Queue And Watchdog]], [[Epics And Dependencies]], [[Agent Task CLI To API Map]].