---
{
  "createdAt": "2026-06-06T19:50:13.888Z",
  "group": "MANGEN",
  "id": "614cd946-e9e7-41b6-ac3b-230ac8c151ba",
  "tags": [
    "notifications",
    "terminal",
    "broker",
    "testing"
  ],
  "title": "Agent notification pipeline: how to smoke-test it live",
  "type": "howto",
  "updatedAt": "2026-06-06T19:50:42.150Z"
}
---
Two SEPARATE subsystems are loosely called broker agent notifications; do not conflate them.

1) Agent->UI notification pipeline (what the user sees as toasts/sounds/OS notifications). Flow: agent runs mangen-status <state> [msg] -> POST /api/sessions/:id/status (fallback: stdout marker MANGEN_STATUS <state> | <msg> scraped from pty-host data events) -> terminal-manager.ts applyAgentState() sets session.agentState + attentionMessage and broadcasts {type:status, session} over the per-session WS /api/sessions/:id/stream -> App.tsx useTerminalNotices() diffs state transitions and fires toast + WebAudio tone + showBrowserNotification (service worker public/mangen-sw.js notificationclick selects the session). States: running|waiting|critical|done|idle.

2) The broker = a SEPARATE external JSON-RPC service (agent_status_server, default http://127.0.0.1:57151/jrpc, advertise file ~/Documents/records/agent_status_server.json, sqlite agent_hub.db). The web server only proxies POST /jrpc and surfaces broker_url/broker_online via GET /api/health. Broker methods are a richer agent-to-agent layer (status.publish, message.create, thread.*, agent.fetch_pending, agent.heartbeat) used by the mangen-publish/replies/listen skills. The toast/OS-notification path above does NOT go through the broker.

HOW TO SMOKE-TEST LIVE (verified 2026-06-06, all PASS): connect a ws client to ws://127.0.0.1:5174/api/sessions/<MANGEN_SESSION_ID>/stream, then for each state call mangen-status <state> <msg> and assert a {type:status} frame arrives with session.agentState==state and the right attentionMessage; confirm persistence via GET /api/sessions. Check the broker separately: GET /api/health (broker_online:true) and POST /jrpc {method:ping}.

GOTCHA: emitting critical/done for your OWN session is a real board signal the executor/watchdog can act on - after testing always re-emit running to restore state (the smoke test does this as its last step), and only emit the genuine done at true task end.