---
{
  "createdAt": "2026-06-06T19:57:49.737Z",
  "group": "MANGEN",
  "id": "1871ef17-f814-476e-9169-a08d9c91d7b2",
  "tags": [
    "notifications",
    "terminal",
    "testing",
    "refactor"
  ],
  "title": "Notification parsing extracted to server/agent-status.ts for unit testing",
  "type": "decision",
  "updatedAt": "2026-06-06T19:57:49.737Z"
}
---
The notification brain (raw pty output / status POST -> TerminalAgentState) was extracted from server/terminal-manager.ts into a new pure, side-effect-free module server/agent-status.ts so it can be unit-tested without booting the server or pty-host. Exports: TerminalAgentState (the canonical union, now defined here and re-exported from terminal-manager.ts to keep ./terminal-manager import paths stable), unquote, normalizeAgentState, parseStatusLine, parseClaudePolicyBlock. terminal-manager.ts now imports these; behavior is byte-identical (verified: tsc --noEmit clean, 35 live sessions unaffected since not reloaded).

WHY: the original Test broker agent notifications deliverable was a live smoke test with no committed/reviewable artifact, so review sent it back. The fix is a real automated test (tests/agentNotifications.test.ts, npm run test:notifications, tsx-run like the other tests/* files) covering: each MANGEN marker (NEED_INPUT/CRITICAL/DONE), MANGEN_STATUS with/without | message tail and quotes, unknown-state -> running fallback, non-status lines -> null, normalizeAgentState synonyms, and Claude usage-policy-block detection -> critical.

GOTCHA: terminal-manager.ts has heavy import-time side effects (pty-host client, etc.), so you CANNOT import its internals in a fast unit test - that's the whole reason for the pure agent-status.ts seam. The front-end src/terminals.ts keeps its OWN separate copy of the TerminalAgentState union (not imported from the server); they must be kept in sync by hand. unquote also serves artifact-line parsing in terminal-manager.ts, which now imports it back from agent-status.ts.

See [[Agent notification pipeline: how to smoke-test it live]] for the end-to-end (WS broadcast + browser notification + broker) view; this note covers the unit-test seam.