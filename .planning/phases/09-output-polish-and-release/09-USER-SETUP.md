# Phase 9: User Setup Required

**Generated:** 2026-12-08
**Phase:** 09-output-polish-and-release
**Status:** Complete (2026-12-08: v0.13.0 published and pushed, `cable-report` label created)

Nothing in this phase is pushed. After you push the release, one GitHub setting remains.

## Dashboard Configuration

- [x] **Create the `cable-report` label** (from plan 09-06)
  - Location: GitHub -> abrauchli/usbeehive -> Issues -> Labels -> New label
  - Set to: name `cable-report`
  - Notes: `.github/ISSUE_TEMPLATE/cable-report.yml` sets `labels: ["cable-report"]`; GitHub attaches the label only when it exists in the repository. The `--report` link carries no `labels=` parameter on purpose.

## Verification

Run `usbeehive --report` on a machine with a USB-C cable, open the printed link while signed in to GitHub, and check that the "Cable report" form opens with the Report field filled. Submitting a test issue should show the `cable-report` label.

---

**Once all items complete:** Mark status as "Complete" at top of file.
