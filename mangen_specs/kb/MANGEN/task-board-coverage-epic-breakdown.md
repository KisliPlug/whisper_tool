---
{
  "createdAt": "2026-06-06T19:11:05.195Z",
  "group": "MANGEN",
  "id": "969e424f-b9b6-460f-8160-754ed229d10e",
  "tags": [
    "task-board testing decision"
  ],
  "title": "Task Board Coverage Epic Breakdown",
  "type": "decision",
  "updatedAt": "2026-06-06T19:11:05.195Z"
}
---
For [[test_covering]], create the shared web test harness first, then split coverage by file ownership: store persistence, TerminalManager lifecycle/watchdog, API and CLI helpers, UI browser tests, broker notification tests, full board E2E, and reload preflight last. This ordering lets independent lanes run in parallel while shared files remain serialized. Related notes: [[Task Board Lifecycle Test Gotchas]], [[Reload Preflight Requires Complete Suite]].