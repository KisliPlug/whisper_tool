---
{
  "createdAt": "2026-06-08T06:33:45.140Z",
  "group": "MANGEN",
  "id": "dd11964e-0ee7-45cd-a996-f65208ab0835",
  "tags": [
    "tasks attachments artifacts"
  ],
  "title": "Task Files Are Task-Scoped Attachments",
  "type": "decision",
  "updatedAt": "2026-06-08T06:33:45.140Z"
}
---
Task file support should not reuse transient terminal attachment insertion as the durable source of truth. The spec requires task_attachments records with upload and from-path APIs, preview through existing artifact/file viewer conventions, attachmentCount on task list responses, and prompts that list attachment paths without inlining large contents. Removing an attachment removes the task record only; the file remains on disk like terminal artifact removal. Related: [[Task Manual User Review Gate]].