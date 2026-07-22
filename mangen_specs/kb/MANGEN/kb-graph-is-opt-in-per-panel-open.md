---
{
  "createdAt": "2026-06-08T10:11:52.528Z",
  "group": "MANGEN",
  "id": "9b2b69fd-658e-42f0-8fd5-1b1d10a6f4b3",
  "tags": [
    "kb ui performance decision"
  ],
  "title": "KB graph is opt-in per panel open",
  "type": "decision",
  "updatedAt": "2026-06-08T10:32:26.991Z"
}
---
Decision for MANGEN task 7c686f19: KbPanel graph visibility initializes hidden on every mount and is never persisted. Hidden means no initial /api/kb/graph request, no KbGraph lazy import or render, no force canvas, and no graph resizer. Show graph explicitly loads graph data; Hide graph unmounts it and resets graph state to null.

IMPLEMENTED (2026-06-08): state is graphVisible/graphLoading/graphError plus graph: GraphData|null where null=unloaded (so the header never shows a misleading "0 links"). Loading is split into loadNotes()/loadGraph()/reloadVisibleData(); refresh/save/delete reload the graph only when graphVisible. Header metadata comes from the pure helper src/kb/kbGraphState.ts (deriveKbGraphMeta + kbGraphMetaLabel -> "graph hidden" | "graph loading" | "graph error" | "N links"). Toggle: data-testid kb-graph-toggle, aria-expanded, aria-controls=kb-graph-region. Graph fetch failure shows a graph-local error + Retry inside kb-graph-pane and keeps notes usable. The per-group document split ratio (kbLayout.ts) still applies only to the expanded layout.

Related: [[KB hidden graph endpoint gotcha]], [[KbPanel lazy graph test flush gotcha]].