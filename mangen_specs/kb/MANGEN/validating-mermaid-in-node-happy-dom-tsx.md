---
{
  "createdAt": "2026-06-08T09:00:40.716Z",
  "group": "MANGEN",
  "id": "f144745e-fc19-49d8-bfb8-d97c92e8c939",
  "tags": [
    "markdown mermaid node howto"
  ],
  "title": "Validating Mermaid in Node (happy-dom + tsx)",
  "type": "howto",
  "updatedAt": "2026-06-08T09:00:40.716Z"
}
---
HOWTO (task 40a037ac). mermaid.parse needs browser globals (document/DOMParser/SVG) it lacks in Node. scripts/validate-mermaid.mjs runs the SAME shared TS validator (src/markdown/mermaidValidation.ts) in Node by: (1) new Window() from happy-dom and assigning DOM globals to globalThis with a defensive setter (navigator is getter-only in Node 22 - assigning directly throws, so try/catch + defineProperty); (2) `register()` from tsx/esm/api so the .ts can be dynamically imported; (3) import the validator and run. PS wrapper mangen-validate-mermaid.ps1 + task-create/update.ps1 call `node validate-mermaid.mjs <file>` and abort on non-zero before any HTTP. Exit 0=valid/none, 1=invalid, 2=usage/IO. Vitest unit test uses `// @vitest-environment happy-dom` so it parses with real mermaid. See [[Mermaid accepts two sequence messages on one line]].