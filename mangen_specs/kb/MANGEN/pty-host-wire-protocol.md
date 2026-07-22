---
{
  "createdAt": "2026-06-06T19:28:54.716Z",
  "group": "MANGEN",
  "id": "b50505ba-69c7-4414-a385-5caf4225091c",
  "tags": [
    "pty"
  ],
  "title": "PTY Host Wire Protocol",
  "type": "reference",
  "updatedAt": "2026-06-06T19:28:54.716Z"
}
---
The WebSocket protocol between web-server and pty-host (server/pty-host-protocol.ts):
- web -> host: create, write, resize, kill, list, subscribe, unsubscribe.
- host -> web: reply, created, data (seq+data), gap (requested seq was evicted), exit.

Part of [[Terminal IO Path]].