---
{
  "createdAt": "2026-06-08T13:34:16.631Z",
  "group": "MANGEN",
  "id": "08cd0026-2705-4221-bbd1-772dc1a344df",
  "tags": [
    "refactoring planning"
  ],
  "title": "Oversized Source Refactor Inventory",
  "type": "reference",
  "updatedAt": "2026-06-08T13:34:16.631Z"
}
---
Refactoring epic [[Рефакторниг]] was broken into cards for the oversized source files found on 2026-06-08: mangen_web/src/App.tsx, mangen_web/server/terminal-manager.ts, mangen_web/server/terminal-store.ts, mangen_web/server/mangen-web-server.ts, mangen_web/src/svg/SvgVisualViewer.tsx, mangen_broker/agent_message_store.py, git-lab/quartz/quartz/cli/plugin-git-handlers.js, and git-lab/quartz/quartz/plugins/loader/gitLoader.ts. git-lab/quartz/quartz/util/emojimap.json is also over 1000 lines but was intentionally excluded because it is static JSON data, not code to refactor. Each card requires tests before movement and no replacement source file over 1000 lines.