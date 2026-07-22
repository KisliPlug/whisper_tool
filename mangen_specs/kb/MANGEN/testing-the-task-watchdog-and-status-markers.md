---
{
  "createdAt": "2026-06-07T12:25:11.771Z",
  "group": "MANGEN",
  "id": "f8209a87-c149-412b-ab06-9a3f572d28fe",
  "tags": [
    "testing watchdog terminal-manager"
  ],
  "title": "Testing the task watchdog and status markers",
  "type": "howto",
  "updatedAt": "2026-06-07T12:25:11.771Z"
}
---
How to unit-test TerminalManager's watchdog/status paths. Construct with new TerminalManager(host, { startWatchdogs:false, taskWatchdog:{stallMs,cooldownMs,maxAuto,restartSilenceMs} }) and drive one pass via the public runTaskWatchdogTick(now) with an injected now (no real 60s wait). Defaults live in DEFAULT_TASK_WATCHDOG and match production. Drive output/markers with FakePtyHost.emitData (see [[Broker test suite]] for the Python analogue). Assert via manager.get(id).agentState / .autoApproveEnabled and manager.getDiagnostics(id) (event 'task-dispatch' | 'task-nudge', details.status). KEY MODEL: exactly ONE in_progress executor task per terminal - the next queued (assigned) card dispatches only when the active one leaves in_progress (approve->Done via reviewTask, or agent reports idle/done while no active card). GOTCHAS: canDispatchTo's non-immediate 'quiet' branch reads real Date.now() (use fake timers + advance for backstop-dispatch tests); MANGEN_STATUS/NEED_INPUT/CRITICAL/DONE markers are only recognized at line start after ANSI strip+trim. Tests: tests/server/terminal-manager.watchdog.test.ts. Relates to [[coding-rules-injection]] (file <=1000 lines).