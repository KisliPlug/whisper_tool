---
{
  "createdAt": "2026-06-07T12:09:00.464Z",
  "group": "MANGEN",
  "id": "ad628933-33fc-47d4-80b1-4f6060e64fad",
  "tags": [
    "broker testing"
  ],
  "title": "Broker test suite",
  "type": "howto",
  "updatedAt": "2026-06-07T12:09:00.464Z"
}
---
stdlib unittest suite at mangen_broker/tests/ covers AgentMessageStore + JSON-RPC server + help/skill text. Run from repo root: python -m unittest discover -s mangen_broker\tests. Conventions: temp SQLite per test (never ~/Documents/records/agent_hub.db); server tests bind port 0 + advertise_file=''; no __init__.py in tests dir + per-file sys.path bootstrap to repo root. Gotcha: a new broker thread starts unread (acked=0); the ack-before-progress gate (-32010) blocks message.create on a thread with a delivered-but-unacked human reply. See [[coding-rules-injection]] for the 500/1000-line file rule the tests honor.