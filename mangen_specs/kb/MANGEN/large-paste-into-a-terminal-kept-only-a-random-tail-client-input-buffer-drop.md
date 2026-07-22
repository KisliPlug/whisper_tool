---
{
  "createdAt": "2026-06-07T13:43:01.494Z",
  "group": "MANGEN",
  "id": "3740ab5c-ba48-4896-804d-4eccd521dd62",
  "tags": [
    "terminal ui pty"
  ],
  "title": "Large paste into a terminal kept only a random tail (client input buffer drop)",
  "type": "gotcha",
  "updatedAt": "2026-06-07T13:43:01.494Z"
}
---
Symptom: pasting a big block of text into a MANGEN terminal left only a random partial fragment. Root cause (client): src/App.tsx onData buffers input via enqueuePendingInput while the socket isn't OPEN or a snapshot is replaying (snapshotReplayRef) -- and the old buffer capped at pendingInputMaxBytes=4096 by DROPPING the FRONT of the queue (queue.shift()) on overflow, so a multi-chunk paste during snapshot replay (which happens right after you click/select a terminal or on reconnect) lost everything but the last ~4KB. Partial is worse than empty: a truncated command can execute. Fix (shipped): raised the cap to 262144 (holds a whole large paste) and on overflow drop the WHOLE pending buffer + emit an 'input-buffer-overflow' diagnostic instead of a silent partial. Secondary layer (server): server/pty-host.ts wrote msg.data to node-pty in ONE call; a single oversized write can be dropped by the Windows ConPTY input buffer, so writes are now sliced into PTY_WRITE_CHUNK (8KB) pieces synchronously (preserves order, no reorder risk). Note the DIRECT send path (socket OPEN, not replaying) sends each onData straight to the server, so an already-attached terminal relies on the pty-chunking layer, not the client buffer. Related: [[Input freeze fix]], [[WS reconnect]].