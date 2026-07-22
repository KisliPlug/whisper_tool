---
{
  "createdAt": "2026-06-07T11:05:23.687Z",
  "group": "MANGEN",
  "id": "e4becc40-dda8-4128-8ee4-00a53024ddc2",
  "tags": [
    "terminal-manager testing"
  ],
  "title": "Testing TerminalManager lifecycle with FakePtyHost",
  "type": "howto",
  "updatedAt": "2026-06-07T11:05:23.687Z"
}
---
How to unit-test the terminal lifecycle in server/terminal-manager.ts.

DECISION: TerminalManager's constructor now takes the structural interface `PtyHostLike` (exported from terminal-manager.ts) instead of the concrete `PtyHostClient`. The real client still satisfies it structurally (mangen-web-server passes `new PtyHostClient(...)` unchanged), but tests inject `tests/helpers/fake-pty-host.ts` (`FakePtyHost`) - an in-memory stand-in, no pty-host process / WebSocket. PtyHostLike covers only what the manager actually calls: onData/onExit/onGap/onReconnect/create/list/write/resize/kill/subscribe (NOT unsubscribe - manager never calls it).

FakePtyHost records every outbound call (creates/writes/resizes/kills/subscribes) and lets a test DRIVE inbound events: emitData / emitExit / emitGap / emitReconnect / forgetSession. Helpers: writtenTo(id) concatenates all writes; create() auto-assigns incrementing pids from 1000.

GOTCHAS:
- The manager constructor starts 4 setInterval watchdogs (autoContinue/autoApprove/activity/task) + a SQLite store. Added `manager.dispose()` (clears all timers via stored handles `activityTimer`/`taskWatchdogTimer` + closes durableStore). Tests MUST call dispose() in afterEach or Vitest never exits.
- Persistence is keyed off env vars `MANGEN_TERMINAL_DB` (sqlite) and `MANGEN_TERMINAL_STORE` (json snapshot). Point both at a throwaway temp dir BEFORE `new TerminalManager()` (they are read at construction) so tests never touch the real session store. Use a unique filename per manager for isolation.
- reconcileWithHost runs `this.ptyHost.list().then(...)` (async). After emitReconnect(), `await Promise.resolve()` x2 to flush microtasks before asserting subscribe/exited state.
- create()/restart() schedule a 150ms deferred command write only when a command is set. Create terminals with `agentMode:false` and no command to keep tests deterministic.
- TerminalSessionSummary does NOT expose live/pid; assert lifecycle via summary.status (running/exited), exitCode, getTranscript(), and the FakePtyHost call records.

Suite: tests/server/terminal-manager.lifecycle.test.ts (13 tests, `npm run test:lifecycle`). Lives under tests/<area>/ so Vitest owns it (root-level tests/*.test.ts are excluded legacy tsx scripts). Builds on [[Task Board Coverage Epic Breakdown]].