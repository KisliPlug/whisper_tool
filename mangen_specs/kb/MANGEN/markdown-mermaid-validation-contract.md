---
{
  "createdAt": "2026-06-08T08:35:07.192Z",
  "group": "MANGEN",
  "id": "5c68632e-a0b0-48f7-8f44-d1f6c651188e",
  "tags": [
    "markdown mermaid validation"
  ],
  "title": "Markdown Mermaid Validation Contract",
  "type": "decision",
  "updatedAt": "2026-06-08T09:04:42.431Z"
}
---
Task 40a037ac-bbc6-4035-9b19-d40904e53298 was refined as [[Validated Mermaid diagrams]]. Durable decision: MANGEN should treat Mermaid validation as a shared Markdown concern, not a task-only patch. The shared renderer is mangen_web/src/markdown/MarkdownView.tsx, editors are MarkdownEditor/DiagramBuilder, and agent scripts mangen-task-create/update must validate --body-file content before posting. Use the installed mermaid package as the source of truth; do not add a flowchart-only allow list because task specs and KB notes need sequenceDiagram and stateDiagram-v2 too. Node-side validation may need happy-dom browser globals.

IMPLEMENTED (2026-06-08): shared validator is mangen_web/src/markdown/mermaidValidation.ts (one source of truth for browser + Node CLI). Two implementation gotchas to read before changing this: [[Mermaid accepts two sequence messages on one line]] (parser does NOT catch the operator bug; needs a targeted lint) and [[Validating Mermaid in Node (happy-dom + tsx)]] (how the Node CLI runs the same validator).