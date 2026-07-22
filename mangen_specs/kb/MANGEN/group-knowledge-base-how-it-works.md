---
{
  "createdAt": "2026-06-06T19:28:54.751Z",
  "group": "MANGEN",
  "id": "60859341-51ab-4afa-8db7-5e3c68305ce6",
  "tags": [
    "kb"
  ],
  "title": "Group Knowledge Base How It Works",
  "type": "howto",
  "updatedAt": "2026-06-06T19:28:54.751Z"
}
---
The group KB (/api/kb, src/kb/, mangen-kb.ps1) is an Obsidian-style note store in SQLite (group_knowledge), scoped per group, with [[wikilinks]] resolved into a forward-link / backlink graph that the UI shows as a tree + force-directed graph + note detail.

CLI:
- mangen-kb add "Title" "Body with [[Link]]" --tags area,kind --type decision|gotcha|reference|howto  (re-adding the same Title UPDATES it - search first to avoid duplicates)
- mangen-kb search "query" | get "Title" | list | area

Conventions: one idea per note; atomic, specific titles (they are the link anchors); link liberally with [[Title]]; search before writing; capture non-obvious decisions WITH the why during work.

See [[Session Identity And Groups]], [[MANGEN Architecture Overview]].