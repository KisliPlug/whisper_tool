---
{
  "createdAt": "2026-06-07T21:43:28.532Z",
  "group": "MANGEN",
  "id": "605e5492-7889-4d32-b4c9-86e88a9922e5",
  "tags": [
    "kb decision"
  ],
  "title": "KB Panel Resizer Scope",
  "type": "decision",
  "updatedAt": "2026-06-07T21:43:28.532Z"
}
---
Spec decision for task 1bb1fcd5-32fe-478b-96f1-80fe94199d52: implement only the graph/document split in KbPanel, store the document ratio per group in localStorage, and keep backend schema/API unchanged because group_knowledge already stores notes and graph links are derived from wikilinks. Related: [[KB Panel Architecture]] and [[KB Mermaid Wikilink Collision]].