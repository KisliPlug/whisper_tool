---
{
  "createdAt": "2026-06-07T12:55:04.480Z",
  "group": "MANGEN",
  "id": "fd28f279-4394-4dc1-a7bf-72c22d2f1362",
  "tags": [
    "mangen force-dispatch agent-routing"
  ],
  "title": "Board Force Uses Selected Agent For Worker Routing",
  "type": "decision",
  "updatedAt": "2026-06-07T12:55:04.480Z"
}
---
Board Force and Add Epic FORCE are separate paths. The board top Agent selector is stored as defaultAgent and must be sent to POST /api/tasks/force-dispatch as agent. Server forceDispatchGroup normalizes that value to AgentKind, reuses only idle terminals whose command matches that agent via shouldReuseForceDispatchTerminal, and spawns new workers with the same requested agent. Empty agent preserves clone-existing behavior. This prevents Agent: Codex + Force from reusing or spawning Claude workers. Related: [[Epic FORCE Executor Selection And Auto-Terminal Lifecycle]], [[Epic Executor Model]].