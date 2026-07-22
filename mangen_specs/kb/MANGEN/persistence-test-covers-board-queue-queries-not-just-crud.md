---
{
  "createdAt": "2026-06-07T13:14:14.866Z",
  "group": "MANGEN",
  "id": "aaba07ad-1411-446e-96ca-2289017a859f",
  "tags": [
    "task-store persistence"
  ],
  "title": "Persistence test covers board queue queries, not just CRUD",
  "type": "reference",
  "updatedAt": "2026-06-07T13:14:14.866Z"
}
---
tests/store/persistence.test.ts (TerminalSqliteStore) verifies more than create/update/delete round-trips: it also guards the board's boot-resume contract. After a stack restart, planBootResume/resumeBoardAfterBoot re-derive which card each terminal owns by QUERYING the store (not from memory), so these read queries must return the right rows/order off a freshly reopened db file: queuedExecutorTasks(terminalId) -> WHERE assigned_terminal_id=? AND status='assigned' ORDER BY awaiting_rework DESC, created_at ASC (rework-first, then oldest); nextAwaitingRework(terminalId) -> oldest awaiting_rework card by updated_at; terminalHasActiveExecutorTask(terminalId) -> any status='in_progress'; queuedReviews(reviewerId) -> status='review' AND reviewing=0 AND review_blocked=0. Conventions for testing these deterministically: control created_at via createTask's 6th 
ow arg (updateTask always stamps its own updated_at, so don't assert updated_at order -- assert set membership instead); set status/assignment/flags via updateTask. Also covered: createTask defaults persist (status backlog, all booleans false, reworkRoundCount 0, dependsOn/touches []), and a unicode+CRLF body round-trips byte-exact (store-layer guard for the U+FFFD corruption class, see [[Encoding]]). Related: [[TerminalSqliteStore: deleteTask orphans task_notes & task_diffs (no FK cascade)]].