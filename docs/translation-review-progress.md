# Translation review, round 13

## Status

Complete. All current-master English originals and translations in this round have been reviewed.
Reviewed content commit: `6b2ee7d1dc39c073b0f885c440208ac8df89ba33`. REVIEWED points to that concrete commit.
The final baseline check reports zero messages, zero help passages and zero unmarked changes.
The regenerated review page is empty. The completion record is committed separately; all commits remain local.
Checkout: `/Users/andris/Projects/PostalExpress`, local `master`, starting at `3bad9582058bedb5b1fcebfddaf12737c927c1d1` after syncing PR #293.
Previous reviewed baseline: `440eeee74419176a8c9dc205a2986e53a7613805`. Round 12 is complete and archived.
The user requested parallel review and local master commits without pushing. Current repository guidance was used as authorized.
Previous local review commits are preserved and remain unpublished.

## Reviewed and corrected

- English: 10 catalog entries reviewed, 9 values corrected; the complete password-not-accepted help topic reviewed and corrected.
- All 34 target languages reviewed in three parallel groups: 340 catalog entries reviewed, 306 values corrected, 34 complete help topics reviewed and corrected.
- Two new catalog entries per language came from PR #293. Eight older entries per language were reopened because the new behavior uses them too.

General account status, notification titles, compose notes and Outbox reasons now cover accounts that need attention,
including an accepted sign-in with an unavailable mailbox. Tooltip, notification and both IMAP bars avoid diagnosing
IMAP as certainly off. Help describes repeated retries over at least half an hour without promising a fixed timer or
recovery. The title and summary now cover both sign-in and mailbox access. It locates Mac Sign In Again in Accounts and Windows/Linux actions in Properties, limits the displayed last
error to the current run, and describes log folders as defaults and filtering of recognized passwords and tokens.
Existing language plurals, placeholder safety and literal Microsoft error/path text were preserved. Shared decisions
are recorded in `core/locales/GLOSSARY.md`. No runtime implementation or test code was edited by this review.

## Verification

Static localization checks passed with no new issues: 35 languages, 2,135 catalog/help files, 1,669 catalog IDs and
55 help topics per language, 5,775 platform help variants and 2,730 mnemonic scopes. The 560 previously
recorded localized example/reference differences remain accounted for. All 34 language checkers emitted only their
expected removed-review-mark diagnostics (1,724 each). Fluent parsing, placeholders, references, markup and `git diff --check` passed.
Before advancing REVIEWED, all 340 unmarked catalog entries and 306 help passages were matched to exact reviewed scopes.
No queued review marks remain. Final hashes authenticated all catalog/help files and inspected runtime context, with no unaccounted changes.
No tests, builds, GUI sessions, CI checks or workflows were run. Nothing was pushed.

Evidence: `build/i18n-round13-20261130`, with exact before/after ledgers and final manifests for all three language groups.

## Other source branches

PR #295 (Windows modern appearance) remains open. Its two edited wizard labels, removal of three old folder-pane labels
and main-window help need review after integration. No new languages are present on that branch. The unfinished feature
was not merged by this review. Exact source tips are recorded in the state file.
