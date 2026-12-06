# Translation review, round 18

## Resume here

All content reviewed and statically validated in `/Users/andris/Projects/PostalExpress`, branch `master`.
Pending and english_pending are empty. Next: commit this reviewed content with hooks disabled, then set REVIEWED to that concrete commit, verify exact zero review counts, regenerate ignored HTML, archive round 18 and commit the baseline/records separately. Do not mark the round complete before those steps.
REVIEWED remains `d8868cedaa43ec5e872ff12c13959f764c0df2cb` until the reviewed content commit exists.

This invocation began at `01dd68169ff770ee58c6cf99af5d1255c2dd8565`. Completed round 17 archives were verified byte-for-byte and preserved. Exact initial inventory, text, hashes and source tips are in `build/i18n-round18-20261206/before.json` and `refs.txt`. Current catalog/help directories and the registered list agree on 35 languages.

## Work in this invocation

Reviewed **35 catalog entries across all 35 current languages**, plus **4 full English help topics** in changed implementation context: Settings, Read Messages, Conversations and Find Messages. Retained the English heading **Light and Dark Mode** and 32 target values. Russian now uses `Светлый и темный режимы`; Ukrainian uses `Світлий і темний режими`, naming both modes with a plural noun. Exactly 34 target review marks were removed after language review. No help text changed. All three parallel worker manifests match the final English revision 1 hashes; the state records exact IDs/topics, per-value/file before/after hashes, changed-value counts and decisions.

The heading covers Appearance and Dark Messages on General, displayed as a Windows group box or Linux preferences group. Mac uses the Appearance choice's own label. Shared guidance and Russian/Ukrainian notes record this distinction. The filtered-list reselection and Windows message-body visibility fixes preserve existing documented actions, states and filter behavior. No sign-in images, installer or desktop metadata need regeneration.

## Static validation and reconciliation

Passed completeness for 210 catalogs (58,765 entries), 1,925 help topics, 5,775 platform-filtered documents and 2,765 access-key scopes. Node check-language diagnostics were exactly 58,956 expected missing-draft-mark notices; there were no structural diagnostics. IDs, variables, native selector branches/defaults, markup/references, dynamic controls, literal shortcuts and diff whitespace checks passed. All 563 previously recorded help source/reference differences are unchanged.

The earlier ephemeral Fluent parser is absent and was not rebuilt. Static syntax proof preserves the exact previously validated baseline syntax for unchanged lines and verifies all 70 added/removed noncomment lines as complete simple Fluent declarations. All 5,000 selectors and numeric exceptions remain unchanged. The reused mnemonic helper was checked against current callers and corrected for the renamed Agents help control plus shared Close; all active scoped catalog values equal the reviewed baseline.

Before advancing REVIEWED, the Node review check reports zero waiting messages, zero waiting help passages and 34 unmarked changed entries. Every diagnostic maps exactly to a reviewed target heading. The late audit found no file, English or caller hash drift, missing language/topic or unrelated change. Read-only `git ls-remote origin refs/heads/master` returned `01dd68169ff770ee58c6cf99af5d1255c2dd8565`, matching the tracking ref and contained in this checkout.

Evidence is in `build/i18n-round18-20261206`; active state links all worker manifests and static reports. No tests, builds, GUI sessions, CI queries/workflows, release scripts, fetches, pushes or publication were run. Static review does not claim native-speaker approval or runtime verification.
