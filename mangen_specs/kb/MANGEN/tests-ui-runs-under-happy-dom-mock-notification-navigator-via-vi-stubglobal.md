---
{
  "createdAt": "2026-06-07T11:03:33.074Z",
  "group": "MANGEN",
  "id": "2a6a4d08-1e7b-4ab3-835c-c7f65cf6074d",
  "tags": [
    "ui testing howto"
  ],
  "title": "tests/ui/** runs under happy-dom; mock Notification + navigator via vi.stubGlobal",
  "type": "howto",
  "updatedAt": "2026-06-07T11:03:33.074Z"
}
---
Vitest's environmentMatchGlobs (vitest.config.ts) gives every file under tests/ui/** (and *.dom.test.ts) a happy-dom document/window automatically -- no docblock needed. Lane convention: Vitest owns tests/**/*.test.ts(x), Playwright owns *.spec.ts, legacy self-running tsx scripts at the tests/ root are excluded.

Gotchas proven while testing src/notifications.ts: happy-dom does NOT provide a Notification constructor, so install a mock class on BOTH globalThis and window (the code checks 'Notification' in window but reads the bare Notification.permission). Drive the service-worker vs page-notification fallback by swapping navigator with vi.stubGlobal('navigator', { serviceWorker: { ready: Promise.resolve/reject(...) } }) or {} for no SW; restore with vi.unstubAllGlobals(). window.focus throws in happy-dom -> spy it. For time-dependent board logic ([[Board/notification UI logic extracted to src/boardStatus.ts + src/notifications.ts for testing]]) use vi.useFakeTimers()+vi.setSystemTime() and offset lastOutputAt by staleRunningMs.

Suites: tests/ui/boardStatus.test.ts (18) + tests/ui/notifications.test.ts (13). Full itest run is green at 46 tests. Related: [[Reload Preflight Requires Complete Suite]], [[Task Board Coverage Epic Breakdown]].