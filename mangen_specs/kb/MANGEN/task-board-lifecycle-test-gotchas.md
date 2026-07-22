---
{
  "createdAt": "2026-06-06T19:11:13.332Z",
  "group": "MANGEN",
  "id": "cd58dd0d-91b9-4fcb-905c-758d4c18f6bc",
  "tags": [
    "task-board testing gotcha"
  ],
  "title": "Task Board Lifecycle Test Gotchas",
  "type": "gotcha",
  "updatedAt": "2026-06-06T19:11:13.332Z"
}
---
Current task behavior is split across TerminalSqliteStore and TerminalManager. Store tests must isolate MANGEN_TERMINAL_DB. Manager tests should use a fake PtyHostClient and assert captured writes instead of launching real shells. Key states to cover are autoPending dependency holds, one in_progress task per terminal, reviewing=false queued review cards, awaitingRework priority, reviewer-only Done, and watchdog nudges based on output silence rather than agentState. Related note: [[Task Board Coverage Epic Breakdown]].