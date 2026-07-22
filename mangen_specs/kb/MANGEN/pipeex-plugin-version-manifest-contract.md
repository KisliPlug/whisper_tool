---
{
  "createdAt": "2026-06-06T20:12:25.875Z",
  "group": "MANGEN",
  "id": "f8dc585f-30dd-4a77-8dbb-0a4d12609cbf",
  "tags": [
    "pipeex plugin api release"
  ],
  "title": "PipeeX plugin version manifest contract",
  "type": "decision",
  "updatedAt": "2026-06-06T20:35:31.624Z"
}
---
PipeeX plugin releases are now exposed through /api/plugin/manifest and bundle downloads through /api/plugin/getBundle. Upload remains admin-only for now; future CI should use the existing admin authorization path unless a dedicated token card changes it. The upload endpoint accepts multipart form metadata and preserves legacy ?version= query compatibility for older callers. PluginService is the deterministic gate for new rows: it validates semantic versions, computes SHA256 and size, rejects duplicate channel+version, and rejects duplicate channel+SHA. The EF migration intentionally keeps Channel+Version and Channel+Sha256 as non-unique indexes so legacy duplicate rows can migrate; the service-level duplicate checks enforce the new contract for future uploads. The migration backfills legacy rows using PostgreSQL pgcrypto digest(Bundle, 'sha256'), octet_length(Bundle), Channel=stable, Compatibility=revit-2025, and CreatedAtUtc=UploadDate. See docs/plugin-release-api.md for the external contract.