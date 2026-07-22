---
{
  "createdAt": "2026-06-06T19:28:54.758Z",
  "group": "MANGEN",
  "id": "83e82644-6a6e-435e-9acd-ef759fb8e4ec",
  "tags": [
    "build"
  ],
  "title": "Launchers",
  "type": "reference",
  "updatedAt": "2026-06-06T19:28:54.758Z"
}
---
- mangenrun.ps1 - supervised dev launcher: starts broker + pty-host + web, restarts crashers within a 5-per-60s budget, logs to logs/.
- mangen-tray.ps1 (+ .vbs, Start MANGEN.cmd) - hidden system-tray supervisor; adopts an already-running stack or launches it; no console to babysit.
- mangen-reload.ps1 - hot reload: rebuilds the front-end bundle and restarts ONLY the web process, leaving pty-host (and therefore agents) alive.

See [[Process Topology]], [[Why pty-host Is A Separate Process]].