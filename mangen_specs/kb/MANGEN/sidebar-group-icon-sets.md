---
{
  "createdAt": "2026-06-06T20:14:12.358Z",
  "group": "MANGEN",
  "id": "42cb0a57-25e3-489c-a828-7a3164744f57",
  "tags": [
    "frontend sidebar groups"
  ],
  "title": "Sidebar Group Icon Sets",
  "type": "decision",
  "updatedAt": "2026-06-06T20:14:12.358Z"
}
---
Decision: sidebar group visuals now use named local icon sets in mangen_web/src/App.tsx instead of one small hardcoded pool. Why: the previous 14-item hash pool produced visible duplicate group icons/colors with normal group counts. The settings popover persists the selected set in localStorage key mangen.groupIconSet. Each set currently defines 15 icon/color pairs: Abstract, Animals, Shapes, Tools. Gotcha: groupVisual(name, set, peers) assigns the first unused slot among the current peer group names, so visible groups avoid repeats up to 15 groups; without passing peers it falls back to stable name hashing for single-name callers. Related: Sidebar Group Icon Sets.