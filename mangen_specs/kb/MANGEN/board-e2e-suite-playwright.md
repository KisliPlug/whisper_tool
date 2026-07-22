---
{
  "createdAt": "2026-06-07T14:31:12.882Z",
  "group": "MANGEN",
  "id": "0a952c0b-c734-4bcc-bf4a-4746d26b80b7",
  "tags": [
    "testing e2e"
  ],
  "title": "Board E2E suite (Playwright)",
  "type": "howto",
  "updatedAt": "2026-06-07T14:31:12.882Z"
}
---
Full board E2E (Playwright) lives in tests/e2e/board.spec.ts, booted by tests/helpers/e2e-server.ts (startBoardE2EStack).

Key constraints solved (gotchas):
- The board UI is only reachable via a GROUP, and groups are derived from terminal sessions. So the harness SEEDS one `exited` session into the temp JSON store (MANGEN_TERMINAL_STORE, shape {sessions:[...]}) - this surfaces the group in the sidebar WITHOUT a live pty-host. The server restores from sqlite first, then falls back to the JSON store when sqlite is empty (restorePersistedSessions).
- ISOLATION: the live pty-host owns the default port (57261). The harness sets MANGEN_PTY_HOST_PORT to a free/unused port so ptyHostUrl() points the client into the void; connect() fails gracefully and the E2E server never touches/contaminates the live host. Never run a board E2E without this override or it will adopt live terminals.
- The server serves the client from dist/, so E2E REQUIRES a built client. `npm run test:e2e` / `test:e2e:board` run `vite build` first; the harness throws a clear error if dist/index.html is missing. Needs chromium once: `npm run test:e2e:install`.
- Selectors are text/role based (group name, lane titles Backlog/In progress/Review/Done, "New task" button, "Task title" placeholder, "Add to backlog"). The submit is triggered by submitTask() (Enter in the title field or the Add button).

Coverage now: board opens with lanes; task created via UI renders AND is persisted via the REST API; an API-seeded task appears via the board poll. Extend by adding card edit/comment/resolve, drag between lanes, and delete using the same startBoardE2EStack pattern.

Related: [[Task Board Coverage Epic Breakdown]].