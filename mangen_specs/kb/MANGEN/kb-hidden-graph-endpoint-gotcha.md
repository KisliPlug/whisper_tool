---
{
  "createdAt": "2026-06-08T10:12:02.862Z",
  "group": "MANGEN",
  "id": "c67529fa-dc3e-4360-9bea-eb00e78bcd7e",
  "tags": [
    "kb ui gotcha performance"
  ],
  "title": "KB hidden graph endpoint gotcha",
  "type": "gotcha",
  "updatedAt": "2026-06-08T10:12:02.862Z"
}
---
Gotcha for the KB panel: hiding the graph visually is not enough. While the graph is collapsed, refresh, save, delete, and initial open must skip /api/kb/graph; otherwise the expensive graph computation and graph-derived link summary still spend the resource the user asked to avoid. Tests should assert no graph endpoint call before Show graph and after Hide graph. Related: [[KB graph is opt-in per panel open]].