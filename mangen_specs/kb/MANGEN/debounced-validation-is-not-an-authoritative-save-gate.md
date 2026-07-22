---
{
  "createdAt": "2026-06-08T09:14:23.700Z",
  "group": "MANGEN",
  "id": "6ca67d07-b758-43e0-90ff-2f6aec3dd7db",
  "tags": [
    "markdown mermaid validation gotcha race"
  ],
  "title": "Debounced validation is not an authoritative save gate",
  "type": "gotcha",
  "updatedAt": "2026-06-08T09:14:23.700Z"
}
---
GOTCHA (task 40a037ac, review round 1). The Mermaid validator is debounced for live UX (MarkdownEditor status, DiagramBuilder code error). Relying on that debounced/default state to GATE an action is a race: a user can paste invalid Mermaid and click Add/Save/Insert before the debounce fires, while the gate still reads the stale default "valid". 

Fix pattern: re-validate the CURRENT text synchronously (await validateMarkdownMermaid / validateMermaidSource) INSIDE the action handler (submit/save/apply) right before posting/inserting, and bail if not ok. Keep the debounced disabled-button as UX, but never trust it as the guarantee. Applied in NewTaskForm.submit, App TaskPreview.save, KbPanel.saveDraft, DiagramBuilder.apply. Regression tests click IMMEDIATELY after entering invalid Mermaid and assert create/update/KB-POST/onApply are NOT called. See [[Markdown Mermaid Validation Contract]].