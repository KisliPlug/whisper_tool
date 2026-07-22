---
{
  "createdAt": "2026-06-08T13:09:18.105Z",
  "group": "MANGEN",
  "id": "2cbd5ae4-a570-4df7-a07a-43b7b69da00a",
  "tags": [
    "kb ui gotcha"
  ],
  "title": "KB fetch must check res.ok before json",
  "type": "gotcha",
  "updatedAt": "2026-06-08T13:09:18.105Z"
}
---
Gotcha (KbPanel, review round 1 of task 7c686f19): fetch(...).then(r => r.json()) without checking r.ok masks HTTP errors. A 4xx/5xx from /api/kb/graph still returns a JSON body, so the panel rendered it as a valid EMPTY graph instead of the required graph-local error + Retry. Fix: a shared fetchKbJson(url) helper in KbPanel.tsx that throws Error("Request failed (<status>)") when !res.ok, used by both loadNotes and loadGraph. loadGraph catches it -> setGraphError -> kb-graph-retry; loadNotes -> panel-level error. Regression test in tests/ui/kbPanel.test.tsx: a non-ok /api/kb/graph (status 500 with a JSON body) shows the graph error and keeps notes usable (distinct from the network-throw case). Related: [[KB graph is opt-in per panel open]], [[KB hidden graph endpoint gotcha]].