---
{
  "createdAt": "2026-06-08T07:23:54.726Z",
  "group": "MANGEN",
  "id": "03cce484-c025-4803-a588-1672c2662ab1",
  "tags": [
    "ui testing e2e gotcha"
  ],
  "title": "Board UI is not mountable in happy-dom; test via Playwright e2e",
  "type": "gotcha",
  "updatedAt": "2026-06-08T07:47:13.191Z"
}
---
CONVENTION. The full kanban board lives inline in mangen_web/src/App.tsx, which transitively imports Monaco, xterm, mermaid, react-native-web and 3D viewers - none mount cleanly under happy-dom (vitest). So the WHOLE board is tested in a real browser via Playwright: tests/e2e/*.spec.ts using startBoardE2EStack (isolated server, seeded exited terminal as group + reviewer id, dead pty port). Screenshots: page.screenshot() -> parsePng + isBlank (tests/helpers/png.ts). Phone: setViewportSize(390x844), assert documentElement.scrollWidth<=clientWidth; phone nav = getByLabel("Open <group> task board") + segmented lane TAB selector (getByRole("tab",{name:/Review/})), not the desktop group click.

PATTERN for testable board UI: extract the feature's presentational/light-orchestration pieces into a SEPARATE React-only module (no Monaco/xterm) and inject the heavy bits (body editor, file preview) via render-prop/callback. Example: src/taskUserReview.tsx (NewTaskForm/TaskCardUserReview/TaskUserReviewBanner/TaskAttachmentsSection) used by App.tsx and unit-tested in tests/ui/taskUserReview.test.tsx (createRoot+act, controlled-input native value setter, file input via Object.defineProperty(input,"files",...)). This is how the user-review/attachment UI got happy-dom coverage required by the reviewer. See [[Test harness]].