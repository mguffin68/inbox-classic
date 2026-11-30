# Translation review, round 14

## Status

Complete. All current-master English originals and translations in this round have been reviewed.
Reviewed content commit: `a79cfa608392d6267e98a9fdddc60585d37b4a2f`. REVIEWED points to that concrete commit.
The final baseline check reports zero messages, zero help passages and zero unmarked changes.
The regenerated review page is empty. The completion record is committed separately; all commits remain local.
Checkout: `/Users/andris/Projects/PostalExpress`, local `master`, starting at `c17abe1a4cc243364e68b16a09ffa1321d09e40e`, with PRs #295 and #296 merged.
Previous reviewed baseline: `6b2ee7d1dc39c073b0f885c440208ac8df89ba33`. Round 13 is complete and archived; its commits were already included upstream at the start of this round.
The user requested parallel review and local master commits without pushing. Current repository guidance was used as authorized.

## Reviewed and corrected

- English: 3 catalog entries reviewed, 1 value corrected; 3 complete help topics reviewed and corrected.
- All 34 target languages reviewed in three parallel groups: 102 catalog entries reviewed, 34 values corrected, 102 complete help topics reviewed and corrected.
- Full topics: main-window, options-language and read-messages. No new languages; all 35 registered languages remain complete.
- Three obsolete Windows folder-control IDs per language were removed upstream. No remaining source/help references were found.

The dark-message preference now follows Inbox Classic's appearance, including Windows' separate app color mode and high-contrast precedence.
Shared help covers reading and composing, authored message backgrounds and light printing. Settings now lists all four pages and links to setup sync.
The main-window description covers both classic and column layouts; text-column sorting is limited to the classic layout.
New Windows sidebar instructions and Back/Next labels were checked against their callers. Older inaccuracies in these full topics were corrected,
including conversation-row grouping, encrypted-search protected subjects and unapplied Windows settings changes. Shared decisions are recorded in
`core/locales/GLOSSARY.md`; the help format now lists the existing Sync page. No runtime implementation or test code was edited.

## Verification

Static localization checks passed with no new issues: 35 languages, 2,135 catalog/help files, 1,666 catalog IDs and
55 help topics per language, 5,775 platform help variants and 2,730 mnemonic scopes. The 560 recorded
localized example/reference differences remain accounted for. All 34 language checkers emitted only their expected
removed-review-mark diagnostics (1,721 each). Fluent parsing, placeholders, references, markup and `git diff --check` passed.
Before advancing REVIEWED, all 102 unmarked catalog entries and 387 help passages were matched to exact reviewed scopes.
No queued review marks remain. Final hashes authenticated all catalog/help files and inspected runtime context, with no unaccounted changes.
No tests, builds, GUI sessions, CI checks or workflows were run. Nothing was pushed.

Evidence: `build/i18n-round14-20261130`, with exact before/after ledgers and final manifests for all language groups, including the final three-language handoff.

## Later changes

No additional unmerged feature translation scope was identified. Recheck new source changes in a new round.
