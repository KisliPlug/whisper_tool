---
{
  "createdAt": "2026-06-06T19:59:17.209Z",
  "group": "MANGEN",
  "id": "2821a1ef-7b4c-48d1-82b6-699f682713ba",
  "tags": [
    "mangen",
    "task-board",
    "selection"
  ],
  "title": "Task board Shift range selection",
  "type": "decision",
  "updatedAt": "2026-06-06T19:59:17.209Z"
}
---
Task-card range selection should be implemented through a pure helper that consumes the rendered board order. GroupBoard builds visibleTaskIds from TASK_LANES plus the lane task arrays; Ctrl/Meta/Ctrl-Shift toggles exactly one card and moves the anchor; Shift-only adds the inclusive range from the existing visible anchor, or selects only the clicked card if the anchor is absent. Regression coverage lives in mangen_web/tests with tsx helper tests and a Vite/Puppeteer React fixture.