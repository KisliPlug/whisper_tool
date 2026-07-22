---
{
  "createdAt": "2026-06-08T06:38:18.766Z",
  "group": "MANGEN",
  "id": "bb481e76-ff40-43d4-9a01-6e34da2056a5",
  "tags": [
    "tasks board review attachments decision"
  ],
  "title": "Manual user review gate + task attachments",
  "type": "decision",
  "updatedAt": "2026-06-08T07:24:25.164Z"
}
---
SHIPPED + verified (task 31af431b). Implementation record for the two features designed in [[Task Manual User Review Gate]] and [[Task Files Are Task-Scoped Attachments]].

1) Gate. GroupTask gained requiresUserReview, userReviewState ("not_required"|"not_ready"|"pending"|"approved"), reviewerApprovedAt, userApprovedAt (+attachmentCount overlay in store.listTasks). reviewTask(): when requiresUserReview, approval parks status="review"+userReviewState="pending" (NO new lane); approveUserReview() does ->done + promoteDependents + auto-terminal cleanup (deferred from reviewer approval). sendBackFromUserReview() requires a comment/unresolved comment. updateTask toggle: enable-on-done->400, disable-while-pending->immediate done+note. Endpoint POST /api/tasks/:id/user-review {decision:approve|send_back}.

2) Attachments. task_attachments table; GET/POST /api/tasks/:id/attachments, /from-path, DELETE /:attachmentId. Pure helpers exported from terminal-manager (sanitizeAttachmentFilename, extensionFromContentType, detectArtifactKind, isAllowedArtifactExtension, isPathWithinRoots) reused by mangen-web-server; isPathSafe/getSafeRoots delegate. See [[Task attachment previews need ATTACHMENTS_ROOT as a safe root]].

CLI: mangen-task-create/update --require-user-review|--no-user-review; mangen-task-review "waiting for user approval"; new mangen-task-attach. UI: composer checkbox+staged upload, card pending widget/chips/count, preview banner+Files section reusing ArtifactPreviewBody. UI tested via e2e: see [[Board UI is not mountable in happy-dom; test via Playwright e2e]].

Verified: npm test 179/179, test:e2e 10/10, npm run build clean.
VCS: core files (terminal-manager/store, App.tsx, mangen-web-server) were already dirty at session start -> task-scoped commit not separable; left for operator.