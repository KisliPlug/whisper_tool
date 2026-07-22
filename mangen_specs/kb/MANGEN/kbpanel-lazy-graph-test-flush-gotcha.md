---
{
  "createdAt": "2026-06-08T10:32:33.632Z",
  "group": "MANGEN",
  "id": "aa73dc42-a34a-4941-8d23-94deac9f0009",
  "tags": [
    "kb ui test gotcha"
  ],
  "title": "KbPanel lazy graph test flush gotcha",
  "type": "gotcha",
  "updatedAt": "2026-06-08T10:32:33.632Z"
}
---
Gotcha for KbPanel component tests (tests/ui/kbPanel.test.tsx): KbGraph is React.lazy + Suspense, so after clicking Show graph the mocked force-graph does NOT appear within a single act/flush the first time the chunk resolves. A single flush passes when the file runs in isolation but fails in the full suite (timing). Fix: a flushUntil(predicate) helper that pumps act-flush cycles until force-graph OR kb-graph-retry appears. Do not assert the graph component synchronously after the toggle click. Keep KbGraph lazy (never static-import it from KbPanel or tests) so the bundle stays code-split. Related: [[KB graph is opt-in per panel open]].