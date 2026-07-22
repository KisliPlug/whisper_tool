---
{
  "createdAt": "2026-06-08T17:38:13.166Z",
  "group": "MANGEN",
  "id": "2b592475-5894-4c8b-b721-f7e37ed70ff8",
  "tags": [
    "watchdog terminal decision"
  ],
  "title": "Watchdog stall detection is content-based, not byte-silence",
  "type": "decision",
  "updatedAt": "2026-06-08T17:38:13.166Z"
}
---
The task watchdog (server/terminal-manager.ts runTaskWatchdogTick) decides a terminal is stuck by lack of PROGRESS, not raw byte output. handlePtyData computes computeProgressFingerprint(transcript) on every chunk and only advances session.lastTailChangeAt when the SANITIZED recent screen actually changes; the watchdog stall clock is 
ow - (lastTailChangeAt ?? lastOutputAt). WHY: lastOutputAt-only silence is fooled by a terminal that LOOKS busy but makes no real progress - a repainting TUI, a frozen spinner, or an agent spinning in a failing retry loop (the observed mangen-task-note/mangen-task-diff 500 loop). The fingerprint strips ANSI + braille/box spinner decoration and collapses CONSECUTIVE identical lines, but deliberately KEEPS digits so a live elapsed-time/token counter ticking counts as a heartbeat (a genuinely-thinking agent is NOT flagged; a frozen/looping one is). On a content-stall the watchdog emits a 'task-no-progress' diagnostic (looks busy but isn't) then runs the existing nudge -> restart -> attention escalation. GOTCHA: tests that emit IDENTICAL output every tick to 'keep a terminal alive' will now (correctly) read as stalled; emit distinct output to model real work. Related: [[Terminal request summaries drive waiting stages]].