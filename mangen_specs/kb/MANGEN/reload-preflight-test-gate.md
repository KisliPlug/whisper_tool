---
{
  "createdAt": "2026-06-07T14:47:18.950Z",
  "group": "MANGEN",
  "id": "33982d86-5a0a-4851-a7bb-d9307ec357e7",
  "tags": [
    "ops tests reload mangen"
  ],
  "title": "Reload Preflight Test Gate",
  "type": "decision",
  "updatedAt": "2026-06-07T14:47:18.950Z"
}
---
Decision: mangen-reload.ps1 gates reload with broker unittest, web Vitest, and Playwright E2E before build, snapshot, or killing the web server. The why: reload is the path that makes code live, so failed tests must abort before any running MANGEN web process is touched. -NoBuild only skips the final production build; -SkipTests is the explicit emergency opt-out and must print a warning. Gotcha: ops tests dot-source the real PowerShell script with mocked cmdlets and fake npm/python shims; pass named parameters through a reconstructed command line, because array splatting can pass -NoBuild positionally into Port. Related: [[Full Board E2E Suite]].