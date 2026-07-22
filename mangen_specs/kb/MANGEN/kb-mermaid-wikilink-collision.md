---
{
  "createdAt": "2026-06-07T21:43:36.474Z",
  "group": "MANGEN",
  "id": "d3f48afd-dae3-46f0-98f4-39842fd25d69",
  "tags": [
    "kb gotcha"
  ],
  "title": "KB Mermaid Wikilink Collision",
  "type": "gotcha",
  "updatedAt": "2026-06-07T22:01:17.079Z"
}
---
Mermaid and KB wikilinks both use square-bracket-heavy syntax. The implementation keeps wikilink processing in mangen_web/src/kb/wikiLinks.ts and walks rendered HTML text nodes only, skipping pre, code, a, script, style, and .mermaid-rendered so Mermaid syntax such as A[["Subprocess"]] stays untouched. Regression coverage lives in mangen_web/tests/kb/wikiLinks.test.ts. Related: [[KB Panel Resizer Implementation]].