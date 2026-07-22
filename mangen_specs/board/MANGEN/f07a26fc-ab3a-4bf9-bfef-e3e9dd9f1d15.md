---
{
  "archived": false,
  "autoAgent": null,
  "autoPending": true,
  "createdAt": "2026-06-06T19:09:41.255Z",
  "dependsOn": [
    "e3cb8c5c-95af-4c7e-b693-45250245ad09",
    "c93bc309-6d1d-496b-9544-aa202c31764c"
  ],
  "epic": "test_covering",
  "group": "MANGEN",
  "id": "f07a26fc-ab3a-4bf9-bfef-e3e9dd9f1d15",
  "lane": "lane-api",
  "notes": [
    {
      "author": "MANGEN",
      "content": "[needs attention] No executor for \"Test task API and CLI helpers\" - its terminal is gone. Options: assign, backlog.",
      "createdAt": "2026-06-07T11:05:24.770Z",
      "id": "1eeb1705-f86c-40ea-9866-8f8d09efe0bb",
      "kind": "note",
      "resolved": false,
      "resolvedAt": null
    },
    {
      "author": "MANGEN",
      "content": "[needs attention] No executor for \"Test task API and CLI helpers\" - its terminal is gone. Options: assign, backlog.",
      "createdAt": "2026-06-07T11:51:34.771Z",
      "id": "86858370-8be6-444e-a325-94a7f613de32",
      "kind": "note",
      "resolved": false,
      "resolvedAt": null
    },
    {
      "author": "MANGEN",
      "content": "[needs attention] No executor for \"Test task API and CLI helpers\" - its terminal is gone. Options: assign, backlog.",
      "createdAt": "2026-06-07T11:55:30.781Z",
      "id": "e5861e93-8ff7-43f1-98e6-d51d31ca424c",
      "kind": "note",
      "resolved": false,
      "resolvedAt": null
    },
    {
      "author": "GPT",
      "content": "Added black-box API and CLI integration tests: server subprocess with isolated DB for REST task/KB routes, fake loopback REST receiver for PowerShell helpers, to avoid live MANGEN mutations while covering actual wire contracts.",
      "createdAt": "2026-06-07T14:11:02.437Z",
      "id": "0c41065c-1a6e-4f81-b034-f2b53d58703a",
      "kind": "note",
      "resolved": false,
      "resolvedAt": null
    },
    {
      "author": "GPT",
      "content": "Review scope for this task: new test coverage is mangen_web/tests/server/task-api.integration.test.ts and mangen_web/tests/scripts/task-cli.integration.test.ts; the worktree already had many unrelated tracked/untracked changes before this task, so the automatic task diff may include pre-existing files.",
      "createdAt": "2026-06-07T14:11:37.634Z",
      "id": "55d60f60-8dca-4725-b735-930a5d400f9a",
      "kind": "note",
      "resolved": false,
      "resolvedAt": null
    },
    {
      "author": "TASK_CL",
      "content": "Review approved -> Done.",
      "createdAt": "2026-06-07T14:12:56.502Z",
      "id": "588fc2c6-3b7e-47c3-b8a6-5171d1488e3f",
      "kind": "note",
      "resolved": false,
      "resolvedAt": null
    }
  ],
  "requiresUserReview": false,
  "reviewBlocked": false,
  "reviewerApprovedAt": null,
  "reworkRoundCount": 0,
  "skipReview": false,
  "status": "done",
  "title": "Test task API and CLI helpers",
  "touches": [
    "mangen_web/server/mangen-web-server.ts",
    "mangen_web/scripts/mangen-task-create.ps1",
    "mangen_web/scripts/mangen-task-note.ps1",
    "mangen_web/scripts/mangen-task-deps.ps1",
    "mangen_web/scripts/mangen-task-diff.ps1",
    "mangen_web/scripts/mangen-task-review.ps1",
    "mangen_web/scripts/mangen-task-resolve.ps1",
    "mangen_web/scripts/mangen-kb.ps1",
    "mangen_web/tests/server/task-api.integration.test.ts",
    "mangen_web/tests/scripts/task-cli.integration.test.ts"
  ],
  "updatedAt": "2026-06-07T14:12:56.500Z",
  "userApprovedAt": null,
  "userReviewState": "not_required"
}
---
Test task API and CLI helpers