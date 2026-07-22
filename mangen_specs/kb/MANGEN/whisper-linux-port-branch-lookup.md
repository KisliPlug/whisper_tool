---
{
  "createdAt": "2026-07-05T09:30:10.510Z",
  "group": "MANGEN",
  "id": "90388f53-4475-4ec3-a7bd-f42362cde9bd",
  "tags": [
    "git whisper gotcha"
  ],
  "title": "Whisper linux-port branch lookup",
  "type": "gotcha",
  "updatedAt": "2026-07-05T09:30:10.510Z"
}
---
On 2026-07-05, origin for D:\\REPOS\\whisper was https://github.com/KisliPlug/whisper_tool.git and git ls-remote --heads origin returned only master, not linux-port. If asked to sync linux-port, first confirm the correct remote/fork URL before stashing/switching. Local dirty work should be preserved and restored if the branch is missing. [[Whisper build commands]]