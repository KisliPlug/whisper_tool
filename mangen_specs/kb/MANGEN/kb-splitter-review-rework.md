---
{
  "createdAt": "2026-06-07T22:12:19.937Z",
  "group": "MANGEN",
  "id": "eff2fb3b-ae1a-4c74-ab18-db6c36a0276c",
  "tags": [
    "kb tests"
  ],
  "title": "KB Splitter Review Rework",
  "type": "reference",
  "updatedAt": "2026-06-07T22:12:19.937Z"
}
---
Review round 1 for task 1bb1fcd5-32fe-478b-96f1-80fe94199d52 required two concrete fixes: the splitter in mangen_web/src/kb/KbPanel.tsx must expose a visible focus outline, and mangen_web/tests/e2e/kb-panel.spec.ts must assert both kb-doc-pane and kb-graph-pane height changes after drag. The E2E spec now also checks the computed splitter outline. Related: [[KB Panel Resizer Implementation]], [[KB Mermaid Wikilink Collision]].