---
{
  "createdAt": "2026-06-08T17:38:20.893Z",
  "group": "MANGEN",
  "id": "3f09d6c9-bc39-494b-be71-5f0627eaeb9e",
  "tags": [
    "watchdog supervisor decision"
  ],
  "title": "Stall detection lives in the server watchdog, not the supervisor agent",
  "type": "decision",
  "updatedAt": "2026-06-08T17:38:20.893Z"
}
---
Decision (in response to whether the per-group SUPERVISOR should run the 'is this terminal actually working' feedback loop): the mechanical part - comparing a terminal's latest output snapshot to the previous one to detect 'looks busy but no progress' - is implemented in the deterministic SERVER task watchdog (see [[Watchdog stall detection is content-based, not byte-silence]]), NOT delegated to a supervisor agent. WHY: the watchdog is always-on, deterministic, unit-testable, and already owns the nudge/restart/attention escalation; a supervisor AGENT polling worker output would itself be subject to stalling, token cost, and non-determinism. The supervisor remains for JUDGMENT the deterministic watchdog cannot make (its code comment: 'observes the board and applies judgment the deterministic watchdog can't'), e.g. deciding a card is mis-scoped - not for mechanical heartbeat checks.