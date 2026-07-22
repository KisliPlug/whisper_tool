---
{
  "createdAt": "2026-06-06T19:11:20.986Z",
  "group": "MANGEN",
  "id": "fb11da01-f121-4fa0-afa7-e7802d06bea5",
  "tags": [
    "ops testing decision"
  ],
  "title": "Reload Preflight Requires Complete Suite",
  "type": "decision",
  "updatedAt": "2026-06-06T19:11:20.986Z"
}
---
mangen-reload.ps1 currently rebuilds and restarts only the web server while preserving pty-host and broker PIDs. The test_covering reload task must run after the full suite exists so the script can call real aggregate commands before any web kill happens. Do not let -NoBuild skip tests; use an explicit emergency-only SkipTests switch. Related note: [[Task Board Coverage Epic Breakdown]].