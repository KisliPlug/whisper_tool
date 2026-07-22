---
{
  "createdAt": "2026-06-07T13:42:58.021Z",
  "group": "MANGEN",
  "id": "e569b099-4964-4e8e-a21d-9d5d51af72c0",
  "tags": [
    "gemini terminal-manager agents"
  ],
  "title": "Gemini agents wedge on 'function response parts' 400 after rework; restart fixes it",
  "type": "gotcha",
  "updatedAt": "2026-06-07T13:42:58.021Z"
}
---
Symptom: a task-* Gemini agent sent back for rework gets stuck; its TUI / F12 debug console repeats a 400 from cloudcode-pa.googleapis.com/v1internal:streamGenerateContent: 'Please ensure that the number of function response parts is equal to the number of function call parts of the function call turn.' (status INVALID_ARGUMENT, gaxios-error). Cause: Gemini's chat history has an UNMATCHED tool-call turn (a functionCall with no paired functionResponse, e.g. an interrupted/parallel tool call), so the Gemini API rejects the WHOLE request -- including the injected rework prompt -- forever. MANGEN made it worse: rework (sendTaskBack -> dispatchNextExecutorTask -> injectAndStart in server/terminal-manager.ts) TYPES the rework prompt into the SAME running agent, and injectAndStart sends a double-Enter, which can submit a turn mid-tool-call. The silence watchdog can't recover it because the process stays alive and NOISY (keeps printing the error), so it never looks stalled. Fix (shipped): (1) dispatchNextExecutorTask now restarts the process before injecting rework when isGeminiCommand(session.command) -- gemini launches without --resume, so a fresh process = clean history; the rework prompt + git state carry context; other agents tolerate in-place continuation so it's Gemini-only. (2) new hasGeminiHistoryError(session) scans the lowercased output tail for 'function response parts' + 'function call parts' and, in runTaskWatchdogTick, fires restartAndResume (capped/cooled per card) even though the agent isn't silent. Tests: tests/server/terminal-manager.watchdog.test.ts 'gemini poisoned-history recovery'. Related: [[Self-healing agents]], [[Inject readiness fix]], [[Review loop cap]].