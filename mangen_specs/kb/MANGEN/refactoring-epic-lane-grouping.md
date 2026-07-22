---
{
  "createdAt": "2026-06-08T13:34:33.488Z",
  "group": "MANGEN",
  "id": "e901e36f-54a5-4e91-8324-7f9760a19745",
  "tags": [
    "refactoring concurrency"
  ],
  "title": "Refactoring Epic Lane Grouping",
  "type": "gotcha",
  "updatedAt": "2026-06-08T13:34:33.488Z"
}
---
For [[Oversized Source Refactor Inventory]], lanes were grouped by likely edit collisions: lane-ui-refactor for App.tsx and SvgVisualViewer.tsx, lane-web-server-core for TerminalManager, TerminalSqliteStore, and mangen-web-server routes, lane-broker-store for agent_message_store.py, and lane-quartz-plugin-loader for the two nested Quartz plugin files. Gotcha: both UI and web-route refactors may need browser e2e coverage under mangen_web/tests/e2e; future agents should use narrowly named e2e spec files or coordinate before editing existing shared e2e specs.