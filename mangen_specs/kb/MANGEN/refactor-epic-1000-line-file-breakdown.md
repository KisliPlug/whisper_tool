---
{
  "createdAt": "2026-06-13T12:40:59.667Z",
  "group": "MANGEN",
  "id": "5d3dbbf1-e231-4652-ba85-d4b277f294ff",
  "tags": [
    "refactor architecture decision"
  ],
  "title": "Refactor epic: 1000-line file breakdown",
  "type": "decision",
  "updatedAt": "2026-06-13T12:40:59.667Z"
}
---
The "refactor" epic targets every production source file over the 1000-line hard ceiling (CLAUDE.md rule 4). Investigation (2026-06-13) found exactly 6 offenders (git-lab/quartz is vendored, excluded; *.test.ts excluded): src/App.tsx ~8740, server/terminal-manager.ts ~6956, server/terminal-store.ts ~1752, server/mangen-web-server.ts ~1639, src/svg/SvgVisualViewer.tsx ~1395, mangen_broker/agent_message_store.py ~1024.

Decomposed into 23 board cards across 6 lanes (one lane per file: lane-app, lane-tmgr, lane-store, lane-server, lane-svg, lane-broker). WHY one-lane-per-file: every card in a file lane edits that same top file, so they MUST serialize (no parallel edit races); different files are disjoint subtrees so the 6 lanes run in parallel.

Method per file = TEST-FIRST then dissect (epic rule): card 1 of each lane adds a characterization/safety-net test suite (browser screenshot e2e for UI, integration/unit for backend) that locks current behaviour; all later extraction cards depend on it and must keep it green. Final card per big file is a gate asserting the file is under 1000 lines.

Contract-preservation decisions: terminal-manager and terminal-store stay PUBLIC-API-STABLE facades that delegate to extracted services/sub-stores (DIP) so their callers (mangen-web-server, tests) are untouched and the lanes stay disjoint. mangen-web-server keeps endpoint paths/JSON shapes; SvgVisualViewer keeps its export/props. New module homes: server/terminal/, server/store/, server/http/, server/routes/, src/components/, src/hooks/, src/services/, src/utils/, src/types/, src/constants/, src/svg/utils|hooks|components/, mangen_broker/db|utils|repositories|services/.

GOTCHA: test cards rely on test-runner AUTO-DISCOVERY (vitest tests/**/*.test.ts, playwright tests/e2e/*.spec.ts) and MUST NOT touch package.json/vitest.config/playwright.config - editing those shared files would collapse all lanes into one. See [[Test harness]].