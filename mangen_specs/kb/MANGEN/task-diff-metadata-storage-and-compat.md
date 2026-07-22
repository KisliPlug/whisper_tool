---
{
  "createdAt": "2026-06-08T10:43:04.643Z",
  "group": "MANGEN",
  "id": "86490a5c-9b17-4be4-b0f5-c37741ad81fc",
  "tags": [
    "tasks diff gotcha"
  ],
  "title": "Task Diff Metadata Storage And Compat",
  "type": "gotcha",
  "updatedAt": "2026-06-08T10:43:04.643Z"
}
---
Implementation gotchas for the commit-scoped task diff (task ff9a2099):

- store.setTaskDiff signature is (taskId, filesJson, now?, metadata?) - `now` stays the 3rd positional arg ON PURPOSE so existing callers `setTaskDiff(id, json, now)` keep working; metadata is the optional 4th arg. The manager calls setTaskDiff(id, json, undefined, metadata).
- task_diffs gained columns capture_mode/base_ref/head_ref/commit_sha/commit_subject/warnings_json via the existing swallowed ALTER TABLE pattern; legacy rows read as mode=legacy. Corrupt warnings_json normalizes to [] (rowToTaskDiffMetadata) instead of throwing.
- sanitizeTaskDiffMetadata (exported from terminal-manager) is the single server-side gate: unknown mode -> legacy, refs coerced to string|null, warnings bounded to 20 entries x 500 chars. The HTTP endpoint just forwards body.metadata.
- PowerShell 5.1 has NO ternary - use if/else. mangen-task-diff.ps1 sets [Console]::OutputEncoding=UTF8 so git-object reads (git show) decode non-ASCII faithfully; git objects are rejoined with LF (drops trailing newline) which is why commit-mode original/modified come back without a trailing \n in tests.
- Tests: UI test must vi.mock ../../src/diff/MonacoDiffViewer (monaco-editor will not resolve under happy-dom). The task-api integration test seeds an exited session JSON into MANGEN_TERMINAL_STORE so POST /api/sessions/:id/task-diff has a valid session (requireSession) without a live pty-host.

See [[Task Diff Capture Uses Task Commits]].