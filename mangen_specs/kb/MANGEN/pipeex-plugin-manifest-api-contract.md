---
{
  "createdAt": "2026-06-07T09:46:27.642Z",
  "group": "MANGEN",
  "id": "64db0288-6d35-4c52-a186-d5ccb43b4e70",
  "tags": [
    "pipeex plugin-api"
  ],
  "title": "PipeeX Plugin Manifest API Contract",
  "type": "reference",
  "updatedAt": "2026-06-07T09:46:27.642Z"
}
---
PipeeX plugin releases live in src/PipeeX.ApiService. The manifest contract is implemented by PluginVersionController, PluginService, PluginReleaseModels, and the AddPluginVersionManifest EF migration. Upload stays Admin-role protected for now; GitLab CI should authenticate as an admin-capable API client unless a later task adds a dedicated CI token. Duplicate policy: reject same channel+version and reject duplicate SHA256 globally, while migration indexes stay non-unique so legacy duplicate bundle rows can migrate. See related task notes for d4c973dc-d2f5-4ef6-b1ee-1494f0422e5e.