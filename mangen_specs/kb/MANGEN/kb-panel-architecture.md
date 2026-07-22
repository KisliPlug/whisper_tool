---
{
  "createdAt": "2026-06-07T21:43:21.491Z",
  "group": "MANGEN",
  "id": "20301b14-0006-4555-a85d-b11a7a39379c",
  "tags": [
    "kb reference"
  ],
  "title": "KB Panel Architecture",
  "type": "reference",
  "updatedAt": "2026-06-07T21:43:21.491Z"
}
---
Reference: KB UI is opened from GroupBoard via KbPanel; it fetches /api/kb and /api/kb/graph, renders KbTree left, lazy KbGraph top, and selected document via MarkdownView below. Notes live in group_knowledge and are unique by group/title; graph links are derived from note body wikilinks. Related: [[KB Panel Resizer Scope]].