# Translation review, round 19

## Resume here

**Complete.** Authoritative checkout: `/Users/andris/Projects/PostalExpress`, branch `master`.
No pending catalog entries, help topics or English passages remain.
REVIEWED, reviewed_content_commit and reviewed_baseline all identify `29e4b1efd454944a59d26733bfefe8711c4644c3`.
The baseline, active records and round 19 archives are committed separately from that reviewed content.

This invocation began at `c985ed58b1513b578f30b3845f6934d522cd4bd8`. Completed round 18 archives were verified byte-for-byte and preserved. Exact initial inventory, text, hashes and source tips are in `build/i18n-round19-20261207/before.json` and `refs.txt`. Current catalog/help directories and the registered list agree on 35 languages.

## Work in this invocation

Reviewed **245 catalog entries** across all 35 current languages and **144 full help topics**. English: seven new Linux messages and eight full topics, including implementation-only context. Each target: seven new messages and four full topics (Default mail app, Pictures and tracking, Read messages, Links/scripts/attachments). The latter was reopened from changed caller meaning despite lacking an initial review mark.

Changed 57 catalog values and content in 121 help files, retaining good wording. All marks were cleared only after review. Corrected remote-image conversion and qualified local-address/proxy claims; automatic proxy scripts and password proxies are unsupported. Omarchy instructions now identify version 4, format literal shortcuts and describe the removable bindings block. Full-topic review also repaired older platform caveats, image-processing exceptions and other meaning gaps. The state and worker manifests record exact decisions, IDs/topics, per-value/file hashes and changed-value counts. All workers reconcile against final English revision 2.

## Static validation and reconciliation

Passed completeness for 210 catalogs (59,010 entries), 1,925 help topics and 5,775 platform-filtered documents. Checked 2,800 actual access-key scopes, including the Omarchy question and stripped shared Not Now response. All 59,194 Node language diagnostics are exact expected missing-draft-mark notices; no structural diagnostic was ignored.

The previous ephemeral Fluent parser is absent and was not rebuilt. Incremental static syntax proof retains the exact validated baseline syntax and verifies every changed declaration as plain text with optional variable placeables. All 5,000 selectors and numeric exceptions remain unchanged. Markup, dynamic controls, literal shortcuts, references and diff whitespace passed. Historical help-reference differences remain explicitly compared with the prior audit; no new unexplained difference is accepted. No sign-in image, installer or desktop metadata inputs changed, so no generated asset refresh is required.

Before advancing REVIEWED, the Node review check reports zero waiting messages, zero waiting help passages and 537 unmarked changes. Every diagnostic maps to exact reviewed catalog IDs or help lines. The late audit found no file/English/caller hash drift, missing language/topic or unrelated change. Read-only `git ls-remote origin refs/heads/master` returned `c985ed58b1513b578f30b3845f6934d522cd4bd8`, contained in this checkout; its relation to the tracking ref is recorded.

Evidence: `build/i18n-round19-20261207`. No tests, builds, GUI sessions, CI queries/workflows, release scripts, fetches, pushes or publication were run. Both local commits disable all Git hooks. Static review does not claim native-speaker approval or runtime verification.


After REVIEWED was set to the content commit, `node scripts/i18n-review.mjs --check` exited zero and reported exactly **0 waiting messages, 0 waiting help passages and 0 unmarked changes**. The ignored review HTML was regenerated. Final read-only upstream check returned `c985ed58b1513b578f30b3845f6934d522cd4bd8`, contained in the checkout. All source, English, translation, guidance and worker-manifest hashes still match the completed audit. Round 19 archives preserve these exact records.
