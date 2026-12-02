# Translation review, round 16

## Resume here

**Blocked.** `git fetch origin master` exited 255 because the sandbox denied opening `.git/FETCH_HEAD`: `Operation not permitted`. The user requires stopping on denied actions. No retry, escalation or bypass was attempted. The fetched upstream tip could not be verified, and no commits were made.

Authoritative checkout: `/Users/andris/Projects/PostalExpress`, branch `master`.
Starting commit and unchanged HEAD: `07d9d57e474b1d990b48545be5b8372b6890f5b4`.
Unchanged REVIEWED: `e16f9969936836db5c0f1386c9aa9dd9232030e0`.
Round 15 remains complete in its existing archives; do not overwrite those archives or start another round.

Resolve Git metadata access in the toolchain before resuming this exact round. First reconcile the older English Add Account claims about app-password recognition and guessed versus empty server settings, then freeze final English hashes. Resume the exact target inventory in the state file and `build/i18n-round16-20261202/before.json`. Do not advance REVIEWED while any work remains.

## Work preserved

- English: 13 catalog entries reviewed, values retained. These include the seven new entries and six existing values in changed caller contexts.
- The complete English Add Account topic was read and its new download section corrected: message-list population, centered empty-list status, marks removed per folder, and totals excluding completed folders. The topic remains open for the older provider-advice concerns identified during parallel review.
- Added shared glossary guidance for download progress, formatted counts and arbitrary account names.
- Target reviewers inspected 175 catalog entries and 25 complete topics across their disjoint assignments, but finalized no batches. Their exact findings, hashes and unresolved passages are in the worker manifests and active state.
- No target-language file was changed and no review mark was cleared. All **238 catalog entries and 34 full help topics** across the 34 target languages remain pending. English help reconciliation is separately recorded in `english_pending`.
- The discovered registry has 35 current languages including English; no missing catalog entry or help topic was found in the initial inventory.

## Validation and limitation

Initial `node scripts/i18n-review.mjs --check`: 238 waiting messages, 34 waiting help passages, zero unmarked changes. The initial `--since` scan found no additional translated work since the starting commit; it does not establish final source reconciliation.
Full static validation, final upstream comparison, final review HTML, content commit and baseline/records commit remain undone. No tests, builds, GUI sessions, CI queries/workflows, release scripts, pushes or other publication actions were run.

Evidence: `build/i18n-round16-20261202`, separate from the runner’s logs/results. It contains original text/hash inventory, initial checker logs, failed fetch diagnostic, English revision-1 hashes and all three partial worker manifests. Source/guidance edits and both active progress records are deliberately left in the worktree for resumption.
