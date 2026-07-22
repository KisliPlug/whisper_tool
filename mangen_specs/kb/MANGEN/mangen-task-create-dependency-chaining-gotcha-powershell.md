---
{
  "createdAt": "2026-06-13T12:41:10.254Z",
  "group": "MANGEN",
  "id": "edd3eaf3-04d8-43ad-bb18-92ae8dc0f355",
  "tags": [
    "board tooling gotcha"
  ],
  "title": "mangen-task-create dependency-chaining gotcha (PowerShell)",
  "type": "gotcha",
  "updatedAt": "2026-06-13T12:41:10.254Z"
}
---
GOTCHA when scripting mangen-task-create for --depends-on chains in PowerShell 5.1: the id is emitted via Write-Host (stream 6), and a wrapper function that does Write-Output before `return $id` LEAKS all that text into the captured value -> --depends-on gets garbage tokens (Mermaid,validation,passed,...). Also `6>&1 | Out-String` line-wraps the UUID and truncates it. PUT /api/tasks/:id does NOT accept dependsOn (silently ignored) so you cannot fix deps after the fact - you must DELETE (Invoke-RestMethod -Method Delete /api/tasks/:id) and recreate. Correct pattern: $out = & mangen-task-create @args 6>&1; pick the line matching id=([0-9a-fA-F-]{36}); have the function emit progress only via Write-Host and `return $id` as the sole success-stream output. See [[Refactor epic: 1000-line file breakdown]].