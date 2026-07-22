---
{
  "createdAt": "2026-06-07T11:03:22.020Z",
  "group": "MANGEN",
  "id": "ec7383d2-0f5f-4006-ab22-c9020b9fd888",
  "tags": [
    "ui task-board notifications testing refactor"
  ],
  "title": "Board/notification UI logic extracted to src/boardStatus.ts + src/notifications.ts for testing",
  "type": "decision",
  "updatedAt": "2026-06-07T11:03:22.020Z"
}
---
The board status pills, assign-dropdown labels, and the notification bell used to read their logic from functions inlined in the 8k-line src/App.tsx, which made them untestable (importing App.tsx pulls xterm/three/monaco/mermaid). They were extracted into two dependency-light modules and App.tsx now imports every symbol back -- behaviour is byte-identical.

src/boardStatus.ts: staleRunningMs, isStaleRunningSession, sessionVisualState, RowVisualState, sessionVisualStateForRow, laneAccent, isTerminalFree, terminalStateLabel. Key invariants the tests lock: a running agent silent past staleRunningMs (45s) downgrades to 'waiting' (prefers session.lastOutputAt over updatedAt, which server nudges bump); non-zero exitCode -> 'critical'; sessionVisualStateForRow escalates a long-waiting row to 'critical' past escalateAfterMs (0 disables).

src/notifications.ts: BrowserNotificationPermission type, getBrowserNotificationPermission, showBrowserNotification (service-worker first, page-Notification fallback), showPageNotification, and the permission->color/title/label mappers the bell renders from.

This is the same extract-then-test pattern as [[Notification parsing extracted to server/agent-status.ts for unit testing]] and taskSelection.ts. When adding board/notification UI logic, put pure logic in these modules, not inline in App.tsx, so tests/ui can cover it.