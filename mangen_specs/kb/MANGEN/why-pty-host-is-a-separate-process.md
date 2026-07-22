---
{
  "createdAt": "2026-06-06T19:28:54.709Z",
  "group": "MANGEN",
  "id": "e3e73f2d-4ab8-43be-a417-b7320341f198",
  "tags": [
    "pty",
    "arch"
  ],
  "title": "Why pty-host Is A Separate Process",
  "type": "decision",
  "updatedAt": "2026-06-06T19:28:54.709Z"
}
---
Originally the web server owned the PTYs directly, so restarting or crashing the web killed every running agent and lost its context.

The PTY layer was extracted into a standalone long-lived process so that:
- the web server is effectively stateless about live I/O - it reconnects to pty-host and replays buffered output on startup;
- a web rebuild via mangen-reload.ps1 restarts ONLY the web process; agents keep running;
- native node-pty crashes are isolated and logged to ~/Documents/records/mangen-pty-host-crash.log.

Related: [[Terminal IO Path]], [[Agent Death 0xC000013A]], [[Launchers]].