---
{
  "createdAt": "2026-06-07T10:10:13.108Z",
  "group": "MANGEN",
  "id": "7c15e93f-7c29-49aa-9ba1-ce373f8c6acc",
  "tags": [
    "board terminal-status ui"
  ],
  "title": "Terminal status labels must use sessionVisualState, not raw agentState",
  "type": "gotcha",
  "updatedAt": "2026-06-07T10:10:13.108Z"
}
---
The assign/reassign/reviewer dropdowns in App.tsx render a terminal's state badge. They MUST use `terminalStateLabel(t)` (which wraps `sessionVisualState(session)`), NOT the raw `session.agentState`.

Why: `agentState` only changes on an explicit MANGEN_* marker (MANGEN_STATUS/NEED_INPUT/CRITICAL/DONE, see server/agent-status.ts) or on process exit. An agent that just goes quiet sits at agentState=`running` forever, so every dropdown read `[running]` even when the terminal was idle/waiting. `sessionVisualState` downgrades a stale-running session (silent past staleRunningMs=45s, measured by lastOutputAt) to `waiting`, matching the left-panel icons and lane badges.

Gotcha: the activity-watcher (terminal-manager.ts) only flips `session.isActive` on silence, it never touches agentState. So client-side effective-state derivation is the single source of truth for 'is this terminal actually working'. Any new place that shows a terminal state should go through terminalStateLabel/sessionVisualState. Related: [[Self-healing agents]] staleness handling.