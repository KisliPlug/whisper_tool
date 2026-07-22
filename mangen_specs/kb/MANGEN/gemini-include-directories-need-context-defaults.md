---
{
  "createdAt": "2026-06-06T20:27:02.946Z",
  "group": "MANGEN",
  "id": "3a958393-4d6f-4b0b-9a91-15c4a8c15183",
  "tags": [
    "mangen gemini gotcha context"
  ],
  "title": "Gemini Include Directories Need Context Defaults",
  "type": "gotcha",
  "updatedAt": "2026-06-06T20:27:02.946Z"
}
---
Gemini CLI accepts --include-directories for workspace access, but included directories do not automatically contribute their GEMINI.md context unless context.loadFromIncludeDirectories is true. MANGEN handles this by setting GEMINI_CLI_SYSTEM_DEFAULTS_PATH to scripts/mangen-gemini-context/gemini-system-defaults.json, where context.loadFromIncludeDirectories=true and context.fileName includes GEMINI.md and AGENTS.md. This is a system-defaults path, not a system override, so user/project Gemini settings still take precedence; if a user setting explicitly disables loadFromIncludeDirectories, MANGEN context may not load. See [[Gemini Agent Integration]].