---
{
  "createdAt": "2026-06-06T19:28:54.713Z",
  "group": "MANGEN",
  "id": "acbfa25d-9553-4a27-9ca1-71851cf7868f",
  "tags": [
    "pty"
  ],
  "title": "Terminal IO Path",
  "type": "reference",
  "updatedAt": "2026-06-06T19:28:54.713Z"
}
---
How keystrokes and terminal output flow: browser <-> web-server <-> pty-host <-> agent.

- Spawn: POST /api/sessions -> web sends {kind:create} to pty-host -> node-pty spawns the agent with env MANGEN_SESSION_ID, MANGEN_WEB_URL, the skills/instructions file paths, and the MANGEN_ARTIFACT_MARKER / MANGEN_STATUS_MARKER patterns the web greps from the transcript.
- Output: every chunk gets a monotonic seq. pty-host keeps a ~4MB ring buffer per session and evicts the oldest. A subscriber re-attaches with a fromSeq watermark; pty-host replays everything since that point, sending a gap event first if that seq was already evicted.
- Browser: attaches WS /api/sessions/:id/stream, receives {type:snapshot} then {type:data}. Input goes {type:input} -> web {kind:write} -> pty-host -> agent stdin. Multiple tabs can attach; a primaryClient arbitrates input.
- Reconnect: pty-host-client auto-reconnects with backoff; web reconcileWithHost lists live sessions, bumps each ptyEpoch, and re-subscribes from lastSeq so no output is lost across a web restart.

See [[PTY Host Wire Protocol]], [[Why pty-host Is A Separate Process]].