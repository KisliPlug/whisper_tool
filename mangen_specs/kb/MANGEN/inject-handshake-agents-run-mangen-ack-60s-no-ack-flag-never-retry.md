---
{
  "createdAt": "2026-06-07T16:29:46.113Z",
  "group": "MANGEN",
  "id": "3ca09d3b-ab4d-4d3a-980d-a0f19a3c56c3",
  "tags": [
    "terminal-manager agents inject"
  ],
  "title": "Inject handshake: agents run mangen-ack; 60s no-ack => flag, never retry",
  "type": "howto",
  "updatedAt": "2026-06-07T16:29:46.113Z"
}
---
injectAndStart (server/terminal-manager.ts) no longer guesses whether an injected prompt landed by watching output (a TUI redraw faked success, which let review/rework prompts pile up as 28 unsubmitted '[Pasted text]' blocks in a wedged Claude composer in VISUAL mode). Now it is a deterministic handshake: every injected prompt is prefixed with an instruction to run the mangen-ack CLI FIRST; that script POSTs /api/sessions/:id/inject-ack -> manager.recordInjectAck -> session.injectAckAt. injectAndStart types the prompt ONCE, then polls up to ACK_TIMEOUT_MS=60_000 for injectAckAt to advance past the submit time. On ack -> diagnostic 'inject-confirmed'. On timeout -> onInjectUnacknowledged: diagnostic 'inject-no-ack' + a [needs attention] COMMENT on the card, and it STOPS (no re-typing - re-typing into a wedged composer is what stacked the pastes). The ack is echo-proof because only the agent actually running the command (after the prompt truly submitted) can fire it - a typed-text echo or redraw cannot. New: mangen-ack.ps1 + global:mangen-ack in mangen-terminal-profile.ps1. Tests: tests/server/terminal-manager.watchdog.test.ts 'inject ACK handshake'. Related: [[Gemini agents wedge on 'function response parts' 400 after rework; restart fixes it]], [[Inject readiness fix]], [[Large paste into a terminal kept only a random tail (client input buffer drop)]].