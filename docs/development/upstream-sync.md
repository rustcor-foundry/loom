# Upstream Sync

Loom's upstream intake process now lives in
[`ops/upstream-intake/`](../../ops/upstream-intake/README.md). That directory is
the canonical home for:

- the intake report script
- priority scoring criteria
- Warp changelog/release-source notes
- curated work branch guidance
- the intake plan template

Public upstream updates usually land on Thursday. Run Loom's intake pass on
Friday, or manually when a specific security/stability fix needs review.

The intake script refreshes the local `upstream/master` tracking ref directly
from GitHub before analysis, so the process does not rely on a separate mirror
staying current.

Start a scheduled intake here:

```powershell
git status --short --branch
git pull --ff-only origin main
ops\upstream-intake\intake_report.ps1 -OutputPath .\upstream-intake-report.md
```

The legacy `script/sync-upstream` command remains as a non-destructive wrapper
for the scheduled intake check, but it does not rebase or merge.
