# Translation review, round 16

## Resume here

**Complete.** Authoritative checkout: `/Users/andris/Projects/PostalExpress`, branch `master`.
No pending catalog entries, help topics or English passages remain.
REVIEWED, reviewed_content_commit and reviewed_baseline all identify `9239ccb56c2b65762e266772c59b3259056fc188`.
The baseline, active records and round 16 archives are committed separately from that reviewed content.

This invocation began at `f4bc4e28890140e5128b88e050fe29e5d87ac5ac` and resumed the exact unfinished round begun at `07d9d57e474b1d990b48545be5b8372b6890f5b4`. Its old baseline was `e16f9969936836db5c0f1386c9aa9dd9232030e0`. Prior round archives remain untouched.

## Work completed in this invocation

Reviewed **251 catalog entries and 35 full help topics across all 35 current languages**, including 13 English catalog entries and the complete English Add Account topic. Reconciled all 34 target-language batches against exact final English revision 3 hashes. Changed **36 catalog values**; all 35 Add Account topics were corrected. The original 238 target catalog entries and 34 target topics are fully accounted for in the completed batches.

The help now distinguishes running download marks from waiting tooltips, list population from offline body downloads, centered empty-list status from progress bars, and unfinished-folder totals from whole-account totals. It explains individual folder completion and resumption. Older provider advice now qualifies app-password recognition and distinguishes guessed server names from empty fields after failed or cancelled lookup. Catalog edits preserve arbitrary account names, existing terminology, native plurals and CJK spacing.

## Validation and source reconciliation

Static validation passed for 210 catalog files (58,590 entries), 1,925 help topics, 5,775 platform-filtered documents and 2,765 menu/dialog access-key scopes. The existing Fluent syntax checker, placeholder/selector audit, registered-language and topic checks, markup/references, dynamic control emptiness, preserved shortcuts, changed-ID coverage and `git diff --check` all passed. All 58,786 Node check-language diagnostics were exactly the expected missing-draft-mark notices. The 560 previously recorded help source/reference differences are unchanged; there are no new differences or structural findings.

After setting REVIEWED to the content commit, `node scripts/i18n-review.mjs --check` exited zero and reported exactly **0 waiting messages, 0 waiting help passages and 0 unmarked changes**. The ignored review HTML was regenerated. Final source and translation hashes match the completed records. Read-only `git ls-remote origin refs/heads/master` returned `9af5cc5816d4d5b8a10baeb18ea7332fbfe0340f`, matching the local tracking ref and contained in this checkout. No unrelated or late source changes were found.

Evidence: `build/i18n-round16-resume-20261202`. Earlier partial evidence remains in `build/i18n-round16-20261202`. Exact reviewed IDs/topics, before/after hashes, English hashes, changed-value counts, decisions and checks are in the active state and per-worker manifests. Archived records: `docs/translation-review-round16-state.json` and `docs/translation-review-round16-progress.md`.

No tests, builds, GUI sessions, CI queries/workflows, release scripts, pushes or publication were run. Git commits disable hooks. Static review does not claim native-speaker approval or runtime verification. For future changes, start a new round; do not overwrite these archives.
