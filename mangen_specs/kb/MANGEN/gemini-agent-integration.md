---
{
  "createdAt": "2026-06-06T20:26:44.346Z",
  "group": "MANGEN",
  "id": "e0da8ed8-080f-48f9-8ec2-d7c7922dfce1",
  "tags": [
    "mangen gemini agent decision"
  ],
  "title": "Gemini Agent Integration",
  "type": "decision",
  "updatedAt": "2026-06-06T20:26:44.346Z"
}
---
Google Gemini CLI is now a first-class MANGEN terminal agent alongside Claude and Codex. R0 on this machine found gemini on PATH at C:\Users\kisli\AppData\Roaming\npm\gemini(.cmd), version 0.45.2. The installed CLI supports --approval-mode with yolo, --include-directories, and boolean --sandbox; MANGEN launches Gemini with --approval-mode yolo and sets GEMINI_SANDBOX=false plus GEMINI_CLI_SYSTEM_DEFAULTS_PATH to scripts/mangen-gemini-context/gemini-system-defaults.json. The defaults file enables context.loadFromIncludeDirectories and fileName [GEMINI.md, AGENTS.md], because --include-directories alone does not load included GEMINI.md files by default. Administrative Gemini subcommands mcp/extensions/skills/hooks/gemma/config/auth/login/logout/update/upgrade/help/version are intentionally not auto-wrapped. Related architecture notes: [[Process Topology]], [[Session Identity And Groups]], [[Group Knowledge Base How It Works]].