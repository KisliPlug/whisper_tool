---
{
  "createdAt": "2026-06-07T17:13:44.122Z",
  "group": "MANGEN",
  "id": "1909dd37-ff55-45e3-b252-6f8c5b38c8fd",
  "tags": [
    "ui mobile board tests"
  ],
  "title": "GroupBoard Phone Layout Pattern",
  "type": "decision",
  "updatedAt": "2026-06-07T17:13:44.122Z"
}
---
Decision: GroupBoard uses a separate phone breakpoint at width < 560 while compact < 900 continues to control only the app shell. On phone, board header keeps title, New task, Force, overflow, and close visible; meta, Knowledge base, Add epic, supervisor controls, and default-agent select move into a dismissible overflow menu. Lanes become a horizontally scrollable tab strip plus one full-width active lane; desktop keeps the five-lane flex row with minWidth 230 and drag/drop. The why: phone users need all actions reachable without page-level horizontal scroll, while desktop board behavior must remain unchanged. Gotcha: Playwright mobile helpers must first reveal the terminal list and open the group board through its aria label, because the compact shell may start on a selected terminal. Related: [[Reload Preflight Test Gate]].