---
{
  "createdAt": "2026-06-07T16:48:02.238Z",
  "group": "MANGEN",
  "id": "b54610ec-a259-4fed-9ae3-7b97d20a6397",
  "tags": [
    "ui ux selection"
  ],
  "title": "Shift-click range selection interaction model",
  "type": "decision",
  "updatedAt": "2026-06-07T16:48:02.238Z"
}
---
The task board implements a specific (non-standard) multi-selection model:
- **Ctrl-click / Meta-click**: Toggles individual card selection and sets the range anchor.
- **Ctrl-Shift-click**: Toggles individual card selection (user's 'one-by-one' additive flow).
- **Shift-click**: Selects the inclusive range from the current anchor to the clicked card. Adds this range to existing selection without clearing other selected cards.
- **Selection anchor**: Remains stable during repeated Shift-clicks to allow extending/contracting from the same start point.
- **Fallbacks**: If no anchor exists or the anchor task was deleted, Shift-click treats the clicked card as the new anchor and selects only that card.
- **Clearing**: 'Clear' button and 'Escape' key clear both the selection and the anchor.
- **Implementation**: logic is in 	askSelection.ts (unit-tested), usage is in GroupBoard in App.tsx (integration and browser-tested).