---
{
  "createdAt": "2026-06-08T09:00:40.699Z",
  "group": "MANGEN",
  "id": "0d64b72f-c663-4536-bbb3-402458ed77ef",
  "tags": [
    "markdown mermaid validation gotcha"
  ],
  "title": "Mermaid accepts two sequence messages on one line",
  "type": "gotcha",
  "updatedAt": "2026-06-08T09:00:40.699Z"
}
---
GOTCHA (task 40a037ac). The installed mermaid@11.15 parser ACCEPTS the operator-reported broken sequence line `R->>D: pull  R->>D: migrate` - everything after the first colon is free message text, so the second message silently vanishes into the first one`s text and mermaid.parse does NOT throw. So you cannot rely on the parser alone to reject it.

Fix: src/markdown/mermaidValidation.ts adds a TARGETED lint (not a full grammar) - after a sequenceDiagram parses, scan each physical line for >=2 `actor <arrow> actor :` matches and flag kind "syntax" ("two sequence messages on one line"). The free-text case `A->>B: see A->>B foo` is NOT flagged (no second colon). All other validation is just mermaid.parse(source) (throws -> syntax/unsupported via message). Acceptance criterion required this exact case to fail. See [[Markdown Mermaid Validation Contract]] [[Validating Mermaid in Node (happy-dom + tsx)]].