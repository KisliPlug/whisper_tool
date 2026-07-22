---
{
  "createdAt": "2026-06-07T22:01:07.115Z",
  "group": "MANGEN",
  "id": "85eb4c3b-32f3-4cb7-9f72-b39c07ab6ea0",
  "tags": [
    "kb implementation"
  ],
  "title": "KB Panel Resizer Implementation",
  "type": "reference",
  "updatedAt": "2026-06-07T22:01:07.115Z"
}
---
Task 1bb1fcd5-32fe-478b-96f1-80fe94199d52 implements the KB graph/document split in mangen_web/src/kb/KbPanel.tsx using mangen_web/src/kb/kbLayout.ts for clamped per-group localStorage under mangen.kb.docRatio.<group>. KB prose wikilinks are handled by mangen_web/src/kb/wikiLinks.ts before MarkdownView lazy-renders Mermaid. Test coverage is in tests/kb/kbLayout.test.ts, tests/kb/wikiLinks.test.ts, tests/ui/kbPanel.test.tsx, and tests/e2e/kb-panel.spec.ts. Related: [[KB Panel Architecture]], [[KB Panel Resizer Scope]], [[KB Mermaid Wikilink Collision]].