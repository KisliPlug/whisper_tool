---
{
  "createdAt": "2026-06-07T14:10:49.572Z",
  "group": "MANGEN",
  "id": "38ef86a6-149d-4479-91d4-1cfd3f550356",
  "tags": [
    "tasks tests api cli"
  ],
  "title": "Task API and CLI Integration Tests",
  "type": "decision",
  "updatedAt": "2026-06-07T14:10:49.572Z"
}
---
Decision: keep task API coverage black-box where possible. tests/server/task-api.integration.test.ts starts server/mangen-web-server.ts on a free loopback port with isolated MANGEN_TERMINAL_DB/MANGEN_TERMINAL_STORE and thumbnails disabled, because importing the server directly has production side effects and real session creation depends on the pty-host. tests/scripts/task-cli.integration.test.ts uses a fake loopback REST server and real PowerShell scripts, because the durable contract is the emitted JSON payloads and output behavior without mutating live MANGEN state. Related: [[Task Store Persistence Tests]], [[Task Lifecycle Manager Tests]].