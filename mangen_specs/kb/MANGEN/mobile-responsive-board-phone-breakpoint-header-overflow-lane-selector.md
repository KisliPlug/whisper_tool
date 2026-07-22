---
{
  "createdAt": "2026-06-07T16:57:46.865Z",
  "group": "MANGEN",
  "id": "2bf6ddf3-09f5-4039-9d2e-717c3d1b7564",
  "tags": [
    "ui mobile layout"
  ],
  "title": "Mobile responsive board: phone breakpoint, header overflow, lane selector",
  "type": "decision",
  "updatedAt": "2026-06-07T16:57:46.865Z"
}
---
Decision for making the MANGEN board usable on phones (task 'UI mobile', spec in mangen_specs\ui-mobile-spec.md).

Root cause: the only responsive flag is compact = width < 900 (App.tsx:453-454) and it is NEVER threaded into GroupBoard (App.tsx:1620). So the board header (App.tsx:1909-2026, a non-wrapping flex row with marginLeft:auto on the KB button) and the 5-lane row (App.tsx:2105; each lane minWidth:230 inside overflowX:auto = ~1150px) never adapt and overflow off-screen on a phone.

Locked decisions:
1. Add a distinct phone breakpoint width < 560 (compact < 900 still governs the app-shell row to column flip). Thread it into GroupBoard.
2. Lanes on phone = SEGMENTED LANE SELECTOR: a horizontally-scrollable tab strip (5 tabs with live counts + accent color) and ONE full-width active lane below. No sideways board scroll. activeLane is local GroupBoard state, default backlog.
3. Header on phone = PRIMARY + OVERFLOW: keep New task and Force (and title + close X) always visible; collapse Knowledge base, Add epic, Supervisor + agent selects, and the terminals/free/tasks meta into a '...' overflow popover (reuse the nav Settings popover idiom at App.tsx:1076-1086).
4. Drag-and-drop is desktop-only; phone moves cards via existing assignment selects.
5. Desktop (>= 900) must remain byte-identical. Acceptance includes a phone-viewport Playwright test asserting document scrollWidth <= clientWidth (no full-page horizontal scroll) and reachability of overflow actions.