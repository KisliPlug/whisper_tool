---
{
  "createdAt": "2026-06-06T19:28:54.706Z",
  "group": "MANGEN",
  "id": "14d1d8b8-9c61-4df6-b743-8a038e2bb777",
  "tags": [
    "arch"
  ],
  "title": "Process Topology",
  "type": "reference",
  "updatedAt": "2026-06-06T19:28:54.706Z"
}
---
Three independent OS processes, deliberately decoupled so one crashing/restarting does not down the others:
- mangen-web-server :5174 (Node/tsx) - HTTP API, WebSocket fan-out, session/task/KB state, SQLite. server/mangen-web-server.ts, terminal-manager.ts, terminal-store.ts.
- pty-host :57261 (Node/tsx) - owns every live PTY process + a per-session output ring buffer. server/pty-host.ts.
- mangen_broker :57151 (Python) - cross-session message threads + per-agent context history. Optional; web runs without it.

See [[Why pty-host Is A Separate Process]], [[Persistence Lives In One SQLite DB]], [[Launchers]].