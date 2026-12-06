# Translation review, round 17

## Resume here

**Reviewed and statically validated; awaiting local content and baseline commits.** Authoritative checkout: `/Users/andris/Projects/PostalExpress`, branch `master`.
Starting commit: `44126fa156ada2ba0a6e8bf14aaee753ae9315c3`. REVIEWED remains `9239ccb56c2b65762e266772c59b3259056fc188`.
Completed round 16 archives remain unchanged. Exact initial inventory and text/hashes: `/Users/andris/Projects/PostalExpress/build/i18n-round17-20261206/before.json`.

Next: Reconcile final hashes, static checks and read-only upstream comparison, then commit content and baseline separately.

## Progress this invocation

Reviewed 213 catalog entries and 70 full help topics across 35 languages.
Changed 3 catalog values and prose in 62 help files (review-mark removal excluded).
Pending: 0 target catalog entries and 0 full help topics. English pending is empty.
Completed languages: bg, ca, cs, da, de, el, en, es, et, fi, fr, hr, hu, id, it, ja, ko, lt, lv, nb, nl, pl, pt, pt-BR, ro, ru, sk, sl, sr-Latn, sv, tr, uk, vi, zh-Hans, zh-Hant.

English revision 1 is frozen in `/Users/andris/Projects/PostalExpress/build/i18n-round17-20261206/english-freeze.json`. All completed batches match every exact final English hash and their before/after hashes. Parent owns English, glossary and records; three workers have disjoint target-language ownership. Appearance and Dark Messages are on General. Defaults follow the system, forced Light/Dark override it, and Windows high contrast takes precedence. The complete General scope includes shared Apply/OK/Cancel controls.

## Checks and evidence

Initial Node review check: 204 waiting catalog messages, 272 marked help passages in 68 target topics, zero unmarked changes. Registry and language directories contain 35 languages, with none missing from the inventory. All six changed catalog values and both full topics per language are reviewed; two unchanged English WebView2 failure labels were also inspected against changed callers.

Evidence and per-language manifests: `/Users/andris/Projects/PostalExpress/build/i18n-round17-20261206`. Exact IDs/topics, before/after hashes, frozen English hashes, changed-value counts, decisions and static-check diagnostics are copied into the active state with each completed batch. The old ephemeral Fluent parser binary is absent; no checker is built. Static syntax reconciliation will retain the prior exact parsed baseline for unchanged declarations and inspect every changed/new simple declaration, alongside repository Node checks and unchanged native plural structure.

Read-only upstream check initially matches local origin/master and the checkout at `44126fa156ada2ba0a6e8bf14aaee753ae9315c3`; repeat before completion. No fetch, tests, builds, GUI, CI queries/workflows, release scripts, pushes or publication. Git hooks will be disabled for authorized local commits. REVIEWED will advance only after full review and static validation.

Late audit: origin/master remains `44126fa156ada2ba0a6e8bf14aaee753ae9315c3`, matching the local tracking ref and contained in this checkout. Zero waiting marks remain. All 205 catalog entries and 302 changed help lines reported against the old baseline map to completed batches. No late file drift or unrelated changes were found.
