---
{
  "createdAt": "2026-06-06T19:28:54.761Z",
  "group": "MANGEN",
  "id": "12705b68-6692-4e81-b6c0-3949a230645a",
  "tags": [
    "pty"
  ],
  "title": "Agent Death 0xC000013A",
  "type": "gotcha",
  "updatedAt": "2026-06-06T19:28:54.761Z"
}
---
Agents sometimes exit with code 0xC000013A (Ctrl+C / console-close). Root cause: the pty-host was not detached from the launcher console, so closing or recycling that console signals the whole process group and kills the agents. Fix = detach the pty-host spawn from the launcher console. This is NOT caused by web reloads.

See [[Why pty-host Is A Separate Process]], [[Launchers]].