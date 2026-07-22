---
{
  "createdAt": "2026-06-08T07:23:48.207Z",
  "group": "MANGEN",
  "id": "277530b2-062d-41fe-97cc-e517076084e2",
  "tags": [
    "attachments api gotcha security"
  ],
  "title": "Task attachment previews need ATTACHMENTS_ROOT as a safe root",
  "type": "gotcha",
  "updatedAt": "2026-06-08T07:23:48.207Z"
}
---
GOTCHA (found implementing task 31af431b). Uploaded task attachments are written under MANGEN_ATTACHMENTS_DIR (the attachments root), but the artifact viewers load files through GET /api/file?target=..., which only serves paths inside the safe roots. Originally getSafeRoots() did NOT include the attachments root, so task-attachment previews (and any /api/file fetch of an uploaded file) returned HTTP 403 with a blank panel.

Fix: TerminalManager.getSafeRoots() now adds resolve(process.env.MANGEN_ATTACHMENTS_DIR || <records>/mangen-attachments). isPathSafe/getSafeRoots in mangen-web-server delegate to the manager (single source). If you add a new on-disk store for previewable files, add its root here too. See [[Task Files Are Task-Scoped Attachments]].