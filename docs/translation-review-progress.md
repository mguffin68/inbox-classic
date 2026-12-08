# Translation review, round 20

## Resume here

All content reviewed and statically validated in `/Users/andris/Projects/PostalExpress`, branch `master`.
Pending and english_pending are empty. Next: commit this reviewed content with hooks disabled, set REVIEWED to that concrete commit, verify exact zero review counts, regenerate ignored HTML, archive round 20 and commit baseline/records separately. Do not mark the round complete before these steps.
REVIEWED remains `29e4b1efd454944a59d26733bfefe8711c4644c3` until the reviewed content commit exists.

This invocation began at `4528d86be9efbbc620ee631447a5bf1c3ef579bd`. Completed round 19 archives were verified byte-for-byte and preserved. Exact initial inventory, text, hashes and source tips are in `build/i18n-round20-20261208/before.json` and `refs.txt`. Current catalog/help directories and the registered list agree on 35 languages.

## Work in this invocation

Reviewed **2390 catalog entries** and **75 full help topics** across all current languages. English: 68 entries and seven full topics, including five implementation-context topics retained unchanged. Each target: 68 entries and both full Inspector and Save/print/import topics, plus ten neighboring access-key entries across the language groups. The 70 obsolete source-window title IDs removed by the feature were separately checked against caller removal and recorded.

Changed 239 catalog values and content in 70 help files, retaining good wording. Corrected byte counts, CID-reference and part-limit claims, unencoded attached-message expansion, source display limits, full-part saving and download request wording. Properties help distinguishes a security type from signature/identity verification. Full-topic review also repaired older queued-import and overwrite caveats. Actual-scope access keys now fit Advanced and shared Properties controls. Glossary notes record deliberate terminology and key exceptions. All workers reconcile to exact final English revision 1. State and worker manifests retain IDs/topics, before/after/English hashes, changed-value counts, decisions and empty unresolved lists.

## Static validation and reconciliation

Passed completeness for 210 catalogs (61,285 entries), 1,960 help topics and 5,880 platform-filtered documents. Checked 2,940 actual access-key scopes. All 61,438 Node language diagnostics are exact expected missing-draft-mark notices; no structural diagnostic was ignored.

The absent standalone Fluent parser was not rebuilt. Incremental static syntax proof retains exact validated baseline patterns and checks every new/changed value against the Fluent subset actually used here: inline text/variables or a single variable selector with distinct variants and one default. Independently checked IDs/placeholders and 5,058 selectors, including new native integer plural categories and documented same-form fallbacks. Platform-filtered markup, dynamic controls, literal shortcuts, references and diff whitespace passed. Historical help-reference differences match the prior audit exactly; no new unexplained difference remains. No sign-in image, installer or desktop metadata inputs changed, so no asset generation is required.

Before advancing REVIEWED, the Node review check reports zero waiting messages, zero waiting help passages and 2872 unmarked changes. Every diagnostic maps to an exact reviewed catalog ID or help line. The late audit found no file/English/caller hash drift, missing language/topic or unrelated change. Read-only `git ls-remote origin refs/heads/master` returned `4528d86be9efbbc620ee631447a5bf1c3ef579bd`, matching the tracking ref and contained in this checkout.

Evidence: `build/i18n-round20-20261208`. No tests, builds, GUI sessions, CI queries/workflows, release scripts, fetches, pushes or publication were run. Commits must disable hooks. Static review does not claim native-speaker approval or runtime verification.
