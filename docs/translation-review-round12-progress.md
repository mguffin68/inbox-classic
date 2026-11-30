# Translation review, round 12

## Status

Complete. All current-master English originals and translations in this round have been reviewed.
Reviewed content commit: `440eeee74419176a8c9dc205a2986e53a7613805`. The review baseline points to that concrete commit.
The final baseline check reports zero messages, zero help passages and zero unmarked changes.
This completion record is committed separately. The translation commits and subsequent upstream-sync merge remain local.
Checkout: `/Users/andris/Projects/PostalExpress`, local `master`, starting at `b68dddd5ae0effb6f13f69a50dae574267d391bc`.
Previous reviewed baseline: `cacbccffec3f43c0d02636785b56b148d071796d`. Round 11 is complete and archived.
The user requested parallel language work and local master commits without pushing. Current repository guidance was used as authorized.

## Reviewed and corrected

- English: 8 catalog entries reviewed, 3 values corrected; 3 complete help topics reviewed, 2 with prose edits.
- All 34 target languages reviewed in three parallel groups: 272 catalog entries reviewed, 105 values corrected.
- Three complete help topics per language: conversations, keyboard-shortcuts and read-messages; 105 full-topic reviews including English.
- Target help: 52 topics received prose corrections; review wrappers were removed from all 102 reviewed target topics.

Delivery labels now describe an encrypted or unencrypted connection. Help limits this to one receiving connection
recorded by the provider and distinguishes accepted signing domains from personal identity verification and OpenPGP.
Details open even when the recipient line fits and show listed recipients and available fields. Conversation list rows
stay on one line; Enter/Return opens the message or conversation in its own window, or edits a draft. Related localized
summaries, terminology and grammar were corrected. One existing assertion literal follows the edited English label;
the translation edits change no test logic or runtime implementation. Shared decisions are recorded in `core/locales/GLOSSARY.md`.

## Verification

Static localization checks passed with no new issues: 35 languages, 2,135 catalog/help files, 1,667 catalog IDs and
55 help topics per language, 5,775 platform help variants, and 2,730 mnemonic scopes. The 560 previously recorded
localized example/reference differences are unchanged. All 34 language checkers emitted only their expected removed-review-mark
diagnostics (1,722 each). Fluent parsing, placeholders, references, markup and `git diff --check` passed.
Before advancing REVIEWED, all 272 unmarked catalog entries and 335 help passages were matched to exact reviewed scopes;
no queued review marks remain. Final hashes authenticated all catalog/help files and runtime context, with no unaccounted changes.
No tests, builds, GUI sessions, CI checks or workflows were run. Nothing was pushed.

Evidence: `build/i18n-round12-20261130`, with per-language exact before/after ledgers and final reviewer manifests.

## Other source branches

PR #294 merged upstream during finalization and was synced into local master. Its Windows palette preserves the
existing colors, etched selection frame and details behavior. Parent and independent reviewer found no wording
changes needed. All 2,135 catalog/help hashes and localization-check scripts are unchanged, so the successful
static checks remain applicable.

PR #293 (fix/sign-in-states) remains open at
`89b44a2c3d87f75127a7bc570abbc3e4e50cafae`: two new catalog entries per language (`account-state-bar-imap-off-browser`
and `account-last-error`) and additions to password-not-accepted help await review after integration.
PR #294 (look-palette) is included through upstream merge `b6b27446a8d6551d3a125ad1e5d48f8bee405761`.
PR #293 remains unmerged; this translation review does not merge its unfinished feature.
