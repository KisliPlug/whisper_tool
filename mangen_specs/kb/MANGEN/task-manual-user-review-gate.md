---
{
  "createdAt": "2026-06-08T06:33:36.726Z",
  "group": "MANGEN",
  "id": "a22a3d5e-5595-418c-8e8e-5cd0d4e7388a",
  "tags": [
    "tasks review ui"
  ],
  "title": "Task Manual User Review Gate",
  "type": "decision",
  "updatedAt": "2026-06-08T06:33:36.726Z"
}
---
For task 31af431b-8136-45de-be24-fdcf136a384c, reviewer approval remains the automatic reviewer gate. If requiresUserReview is false, approval moves to Done exactly as today. If true, reviewer approval should keep the card in Review with userReviewState pending and show a reviewer-passed widget; only user approval promotes dependents and applies auto-terminal cleanup. This lets reviewer sessions propose Done while preserving manual monitoring. Related: [[Task Files Are Task-Scoped Attachments]].