---
{
  "createdAt": "2026-06-07T13:04:34.590Z",
  "group": "MANGEN",
  "id": "bfbfe541-b130-4612-a42b-d9f9fe7a9f03",
  "tags": [
    "ui task-card gotcha"
  ],
  "title": "TaskPreview detail modal: layout & shared markdownBodyStyle trap",
  "type": "reference",
  "updatedAt": "2026-06-07T13:07:23.794Z"
}
---
TaskPreview in mangen_web/src/App.tsx owns the board task detail modal. The detail panel should use stable near-fullscreen geometry in all modes: width 96vw, height 94vh, maxHeight 94vh, with the backdrop still centered so the panel sits about 3vh from the top. The single vertical scrollbar belongs to the outer content container (flex:1, minHeight:0, overflowY:auto). Do not remove minHeight:0. Do not edit the shared markdownBodyStyle to remove maxHeight/overflow: that same style is used by markdown artifact previews where the framed internal scrollbar is intentional. For task detail Spec mode, override only the local MarkdownView style with maxHeight:none and overflow:visible so task body, Comments, and Decision history scroll as one flow. Related: [[Board Force Uses Selected Agent For Worker Routing]].