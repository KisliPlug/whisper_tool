---
{
  "createdAt": "2026-06-08T10:29:18.858Z",
  "group": "MANGEN",
  "id": "8c926f7c-816d-4b3b-9f36-545b806d6b47",
  "tags": [
    "tasks recovery auto-terminal"
  ],
  "title": "Auto-pending task without executor can be valid",
  "type": "decision",
  "updatedAt": "2026-06-08T10:29:18.858Z"
}
---
Decision for MANGEN task 25d1016f-ad89-4ce0-84f5-5e28829999e8: an assigned task with autoPending=true and unmet dependencies may intentionally have assignedTerminalId=null. That state must not raise No executor attention. It should show queued dependency state until dependencies are done, then autoExecuteTask can create a worker. This avoids the screenshot bug where queued dependency cards looked broken. Related: [[Stale auto terminal replacement policy]].