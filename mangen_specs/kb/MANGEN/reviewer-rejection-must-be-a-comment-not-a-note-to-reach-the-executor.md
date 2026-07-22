---
{
  "createdAt": "2026-06-07T16:29:49.932Z",
  "group": "MANGEN",
  "id": "4060bfc1-d9ab-4348-bc52-0cede710c3ef",
  "tags": [
    "review terminal-manager agents"
  ],
  "title": "Reviewer rejection must be a comment (not a note) to reach the executor",
  "type": "gotcha",
  "updatedAt": "2026-06-07T16:29:49.932Z"
}
---
Root cause of a non-converging reviewer<->executor loop that hit the 5-round freeze cap on 'Test task store persistence': reviewTask (server/terminal-manager.ts) saved the rejection reason via addTaskNote(taskId, note, author) with NO kind -> defaulted to kind='note' (decision log). But dispatchNextExecutorTask builds the rework prompt from listTaskNotes filtered to kind==='comment' && !resolved. So the reviewer's detailed, actionable rejections were stored but NEVER surfaced to the executor - every rework prompt said 'No specific comments were attached', the executor flew blind, and the reviewer kept asking for the same 3 missing tests for 5 rounds. Fix: reviewTask now stores a rejection as kind='comment' (feedback the agent MUST address; approval stays 'note'). The code's own doc defines kind exactly this way (terminal-manager.ts ~178). Secondary contributor: the rework prompt's 'Original spec' is only task.body (a one-line title) while the reviewer checks against a fuller spec - executor and reviewer should see the SAME spec (follow-up). Tests: tests/server/terminal-manager.watchdog.test.ts 'review rejection reaches the executor'. Related: [[Review loop cap]], [[Inject handshake: agents run mangen-ack; 60s no-ack => flag, never retry]].