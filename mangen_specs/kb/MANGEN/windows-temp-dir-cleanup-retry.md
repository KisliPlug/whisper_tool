---
{
  "createdAt": "2026-06-07T22:01:17.357Z",
  "group": "MANGEN",
  "id": "cafcc9a0-e5ce-460a-8558-0a0094392479",
  "tags": [
    "tests gotcha"
  ],
  "title": "Windows Temp Dir Cleanup Retry",
  "type": "gotcha",
  "updatedAt": "2026-06-07T22:12:34.142Z"
}
---
Full mangen_web npm test on Windows can intermittently fail deleting SQLite temp dirs with ENOTEMPTY after store or TerminalManager shutdown. Tests that own temp dirs should use mangen_web/tests/helpers/fs.ts removeTempDir, which retries cleanup instead of direct fs.rm. This convention now covers store persistence plus server terminal-manager lifecycle, heartbeat, watchdog, ptyHostConnectivity, and terminal-store tests. Related: [[KB Splitter Review Rework]], [[KB Panel Resizer Implementation]].