---
{
  "createdAt": "2026-07-05T09:26:39.915Z",
  "group": "MANGEN",
  "id": "4f9dedd3-798e-4e0b-8c23-4cf1cbc378e3",
  "tags": [
    "build whisper howto"
  ],
  "title": "Whisper build commands",
  "type": "howto",
  "updatedAt": "2026-07-05T09:26:39.915Z"
}
---
Whisper rebuild after pulling remote uses npm run build:annotator for the Electron/Vite annotator, followed by python -m compileall -q app main.py for Python compile validation. README documents both under Installation/Development, so use these checks after sync. [[Whisper Screenshot Annotator]]