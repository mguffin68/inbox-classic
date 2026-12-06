# Translation review, round 17

## Resume here

**Complete.** Authoritative checkout: `/Users/andris/Projects/PostalExpress`, branch `master`.
No pending catalog entries, help topics or English passages remain.
REVIEWED, reviewed_content_commit and reviewed_baseline all identify `d8868cedaa43ec5e872ff12c13959f764c0df2cb`.
The baseline, active records and round 17 archives are committed separately from that reviewed content.

This invocation began at `44126fa156ada2ba0a6e8bf14aaee753ae9315c3`, with REVIEWED at `9239ccb56c2b65762e266772c59b3259056fc188`. Completed round 16 archives remain unchanged. Exact initial inventory, text and hashes are preserved in `build/i18n-round17-20261206/before.json`.

## Work completed in this invocation

Reviewed **213 catalog entries and 70 full help topics across all 35 current languages**. This includes 8 English catalog entries (6 changed source values and 2 retained WebView2 failure labels), both full English help topics, and 205 translated catalog entries. All 34 target batches match the exact final English revision 1 hashes. Changed **3 catalog values** and prose in **62 help files**, excluding review-mark removal. All 204 initial target catalog entries and 68 full target help topics are covered, plus the Russian send-delay note reviewed in the actual dialog.

Appearance and Dark Messages are now described on General. Help distinguishes the system default from forced Light/Dark, unavailable controls from unchecked controls, and Windows high-contrast precedence from app appearance. The whole Settings and Read Messages topics were reviewed, including older prose and each platform branch. Additional edits clarify Undo during the send countdown, one-row conversations, option-label grammar and controls shared by checkboxes and switches. Serbian Light/Dark choices agree with Izgled; the Russian note follows the glossary's е convention. Good wording was retained. Updated shared and language guidance records these decisions and the full General mnemonic scope, including Apply, OK and Cancel.

## Validation and source reconciliation

Static validation passed for 210 catalog files (58,765 entries), 1,925 help topics, 5,775 platform-filtered documents and 2,765 menu/dialog access-key scopes. All 58,956 Node check-language diagnostics were exactly the expected missing-draft-mark notices. Placeholder, selector, registry, markup/reference, dynamic-control, literal-shortcut, changed-ID coverage and git diff checks passed. Native plural branches and numeric exceptions remain unchanged.

The earlier ephemeral standalone Fluent parser is absent and was not rebuilt. Static syntax verification ties every unchanged declaration/continuation to the exact previously parsed baseline; every changed or new noncomment line is a complete simple Fluent declaration. The proof covers all 210 catalogs, with 247 changed simple lines, alongside the repository Node checker. No test or build was needed.

The 560 historical reference/example differences remain recorded. The only new source multiplicity difference is the reviewed Korean explanation repeating the Appearance control name, once on each platform; all references are valid. Two final Chinese Cancel wording edits were reconciled and the static audit rerun against their final hashes. No file or caller hash drift remains. No generated sign-in, installer or desktop assets need updating.

The prebaseline check's 507 diagnostics map exactly to 205 reviewed catalog entries and 302 lines in 68 reviewed target topics. After REVIEWED was set to the content commit, `node scripts/i18n-review.mjs --check` exited zero and reported exactly **0 waiting messages, 0 waiting help passages and 0 unmarked changes**. The ignored review HTML was regenerated. Final read-only `git ls-remote origin refs/heads/master` returned `44126fa156ada2ba0a6e8bf14aaee753ae9315c3`, matching the local tracking ref and contained in this checkout. No unrelated changes were found.

Evidence: `build/i18n-round17-20261206`. Exact IDs/topics, before/after hashes, English hashes, changed-value counts, decisions and checks are in the active state and per-worker manifests. Archived records: `docs/translation-review-round17-state.json` and `docs/translation-review-round17-progress.md`.

No tests, builds, GUI sessions, CI queries/workflows, release scripts, fetches, pushes or publication were run. Git commits disable hooks. Static review does not claim native-speaker approval or runtime verification. For future changes, start a new round; do not overwrite these archives.
