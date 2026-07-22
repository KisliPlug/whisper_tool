---
{
  "createdAt": "2026-06-08T17:42:22.102Z",
  "group": "MANGEN",
  "id": "f8995fb7-147a-4a0b-9020-e4d922b22faf",
  "tags": [
    "mangen-web tasks recovery"
  ],
  "title": "Auto-Pending Tasks Are Validly Unassigned",
  "type": "decision",
  "updatedAt": "2026-06-08T17:42:22.102Z"
}
---
In mangen_web/server/terminal-manager.ts, autoPending=true means board-owned intent to start when dependencies clear. A task in Assigned with autoPending=true, unmet dependsOn, and no assignedTerminalId must not get No executor attention. When dependencies are satisfied, the watchdog treats autoPending or autoTerminal executor ownership as recoverable infrastructure and creates a replacement worker through the existing autoExecute/spawn path. See [[Backlog Reset Clears Auto Executor State]].