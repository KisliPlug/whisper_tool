---
{
  "createdAt": "2026-06-08T15:34:21.868Z",
  "group": "MANGEN",
  "id": "ff6c7474-f974-4b1c-888f-65f8f5654c08",
  "tags": [
    "terminal timing gotcha"
  ],
  "title": "Terminal request summaries drive waiting stages",
  "type": "gotcha",
  "updatedAt": "2026-06-08T16:30:58.631Z"
}
---
Task-card waiting states should be derived from explicit MANGEN_STATUS waiting or MANGEN_NEED_INPUT markers and conservative prompt detection, persisted as sanitized current_request_json on terminal_sessions. Clear the request on user input, running/idle/done status, terminal exit, or superseding progress output. IMPLEMENTATION GOTCHA (shared/terminal-request-detection.ts): detectQuickActions() scans the whole recent tail window (~15 lines), so a prompt like 'Apply changes? (y/n)' followed by later progress output still matches and would return a STALE request labeled with the progress line. detectTerminalRequest must therefore only honor a detected prompt when the LAST meaningful line is itself prompt-like (trailingLineIsPrompt: y/n hint, numbered option, press-enter/esc, a trigger word, or the freeform cue); otherwise return null so the manager clears the superseded prompt. Regression covered in tests/server/terminal-request-detection.test.ts (prompt-then-progress). Related: [[Task timing uses durable spans]].