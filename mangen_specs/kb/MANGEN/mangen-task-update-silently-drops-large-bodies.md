---
{
  "createdAt": "2026-06-06T20:01:01.428Z",
  "group": "MANGEN",
  "id": "f6e0bb72-eeca-49ea-847a-d007e5f3ed0e",
  "tags": [
    "board api"
  ],
  "title": "mangen-task-update Silently Drops Large Bodies",
  "type": "gotcha",
  "updatedAt": "2026-06-06T20:01:01.428Z"
}
---
GOTCHA (high impact, data loss). mangen-task-update.ps1 --body-file can SILENTLY fail to save the spec body while printing a false success ("Task card updated ... (body N chars)" where N is the OLD length).

Observed 2026-06-07 elaborating the GEMINI task: pushing a ~20.7k-char Markdown spec updated the TITLE but left the body as the original 31-char text. No error.

Root cause: the script serialises the PUT payload with Windows PowerShell 5.1 `ConvertTo-Json` (mangen-task-update.ps1:68). On a large/complex string ConvertTo-Json produces a payload where body does not arrive as a non-empty string at the server. The server PUT /api/tasks/:id then sees body.body not-a-string -> passes undefined; terminal-manager.updateTask computes hasRealBody=false (typeof===string && trim().length>0) and keeps the existing body (terminal-manager.ts:760-763). Net: title saved, body discarded, success reported.

The SERVER is fine: a clean PUT (e.g. python urllib json.dumps) of the same 20k body persists correctly. So the bug is the PS 5.1 client serialisation, not the store.

Workarounds:
- After mangen-task-update, VERIFY: GET /api/tasks/<id> and check body length matches what you sent. Do not trust the printed success.
- Or push the body with a clean JSON client (python json.dumps + urllib PUT to /api/tasks/<id>) instead of the .ps1.

Proper fix (not yet done - was out of scope of a spec-only task): make mangen-task-update.ps1 serialise JSON without PS 5.1 ConvertTo-Json (e.g. shell out to node/python, or use a .NET JSON serializer), and/or have terminal-manager.updateTask distinguish "body field absent" from "body present but empty" so a real-but-mis-encoded body is not silently dropped.

Related: [[Task Lifecycle]], [[Persistence Lives In One SQLite DB]], [[Agent Task CLI To API Map]].