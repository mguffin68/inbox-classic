# Translation review, round 19

## Resume here

All content reviewed and statically validated in `/Users/andris/Projects/PostalExpress`, branch `master`.
Pending and english_pending are empty. Next: commit this reviewed content with hooks disabled, then set REVIEWED to that concrete commit, verify exact zero review counts, regenerate ignored HTML, archive round 19 and commit baseline/records separately. Do not mark the round complete before those steps.
REVIEWED remains `fece2c07cd7446830a0e1ccfe5c071705e830e74` until the reviewed content commit exists.

This invocation began at `c985ed58b1513b578f30b3845f6934d522cd4bd8`. Completed round 18 archives were verified byte-for-byte and preserved. Exact initial inventory, text, hashes and source tips are in `build/i18n-round19-20261207/before.json` and `refs.txt`. Current catalog/help directories and the registered list agree on 35 languages.

## Work in this invocation

Reviewed **245 catalog entries** across all 35 current languages and **144 full help topics**. English: seven new Linux messages and eight full topics, including implementation-only context. Each target: seven new messages and four full topics (Default mail app, Pictures and tracking, Read messages, Links/scripts/attachments). The latter was reopened from changed caller meaning despite lacking an initial review mark.

Changed 57 catalog values and content in 121 help files, retaining good wording. All marks were cleared only after review. Corrected remote-image conversion and qualified local-address/proxy claims; automatic proxy scripts and password proxies are unsupported. Omarchy instructions now identify version 4, format literal shortcuts and describe the removable bindings block. Full-topic review also repaired older platform caveats, image-processing exceptions and other meaning gaps. The state and worker manifests record exact decisions, IDs/topics, per-value/file hashes and changed-value counts. All workers reconcile against final English revision 2.

## Static validation and reconciliation

Passed completeness for 210 catalogs (59,010 entries), 1,925 help topics and 5,775 platform-filtered documents. Checked 2,800 actual access-key scopes, including the Omarchy question and stripped shared Not Now response. All 59,194 Node language diagnostics are exact expected missing-draft-mark notices; no structural diagnostic was ignored.

The previous ephemeral Fluent parser is absent and was not rebuilt. Incremental static syntax proof retains the exact validated baseline syntax and verifies every changed declaration as plain text with optional variable placeables. All 5,000 selectors and numeric exceptions remain unchanged. Markup, dynamic controls, literal shortcuts, references and diff whitespace passed. Historical help-reference differences remain explicitly compared with the prior audit; no new unexplained difference is accepted. No sign-in image, installer or desktop metadata inputs changed, so no generated asset refresh is required.

Before advancing REVIEWED, the Node review check reports zero waiting messages, zero waiting help passages and 537 unmarked changes. Every diagnostic maps to exact reviewed catalog IDs or help lines. The late audit found no file/English/caller hash drift, missing language/topic or unrelated change. Read-only `git ls-remote origin refs/heads/master` returned `c985ed58b1513b578f30b3845f6934d522cd4bd8`, contained in this checkout; its relation to the tracking ref is recorded.

Evidence: `build/i18n-round19-20261207`. No tests, builds, GUI sessions, CI queries/workflows, release scripts, fetches, pushes or publication were run. Commits must disable hooks. Static review does not claim native-speaker approval or runtime verification.
