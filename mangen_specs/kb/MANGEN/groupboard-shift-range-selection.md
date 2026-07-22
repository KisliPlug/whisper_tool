---
{
  "createdAt": "2026-06-06T19:18:29.410Z",
  "group": "MANGEN",
  "id": "259dbd3e-1a82-4a72-87e0-8fc80cc76ab3",
  "tags": [
    "ui task-board selection reference"
  ],
  "title": "GroupBoard Shift Range Selection",
  "type": "reference",
  "updatedAt": "2026-06-06T19:18:29.410Z"
}
---
GroupBoard task card multi-select currently lives in mangen_web/src/App.tsx. The requested behavior is: Ctrl/Meta-click toggles one card, Ctrl+Shift-click remains one-by-one toggle, and Shift-only click selects the inclusive visible range from the current anchor to the clicked card. Range order should follow rendered board order from TASK_LANES and byLane, and Clear/Escape must clear both selectedIds and the anchor. Related note: [[Task Board Coverage Epic Breakdown]].