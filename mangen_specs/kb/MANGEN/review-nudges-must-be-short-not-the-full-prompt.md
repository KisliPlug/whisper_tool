---
{
  "createdAt": "2026-06-07T13:48:21.429Z",
  "group": "MANGEN",
  "id": "05736a97-0924-4443-a0b0-6d905ea131d6",
  "tags": [
    "review gotcha"
  ],
  "title": "Review nudges must be short, not the full prompt",
  "type": "gotcha",
  "updatedAt": "2026-06-07T13:48:21.429Z"
}
---
When a card is dispatched to a reviewer (dispatchNextReview -> injectAndStart) the reviewer receives the FULL buildReviewPrompt ONCE. After that the card is theirs; while reading the diff the agent can be silent for minutes with no terminal output. GOTCHA: the task watchdog reads that silence as a stall and calls nudgeTask, which (before this fix) re-injected the ENTIRE buildReviewPrompt every tick - observed landing 3-4x for one card, re-pasting the whole spec/ACs/prior-rejections. RULE: a nudge re-prompts a LIVE agent that already has the card, so it must be a SHORT reminder only - see buildReviewNudge() in server/terminal-manager.ts (terse 'issue your verdict' + the two mangen-task-review commands, no body). The full prompt is correct in exactly two places: at dispatch, and in restartAndResume (terminal-manager.ts:1686) because a restart WIPES the agent context. Do not collapse those back into one shared path. The watchdog already caps nudges (maxAuto) + cools down; the bug was prompt SIZE per nudge, not frequency. Tested in tests/server/terminal-manager.watchdog.test.ts ('nudges a silent review card with a SHORT reminder'). Related: [[Review loop cap]].