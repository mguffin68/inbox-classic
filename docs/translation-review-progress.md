# Translation review, round 15

## Resume here

All review batches and static checks are complete; the content and baseline commits remain to be made.
Authoritative checkout: `/Users/andris/Projects/PostalExpress`, branch `master`.
Starting commit: `ca6f99216dbed2c4707a42cc825d82d2df42c5d3`. REVIEWED remains `a79cfa608392d6267e98a9fdddc60585d37b4a2f` until the reviewed content commit exists.
Exact pending and english_pending are empty. All 35 current registered languages were reconciled against final English revision 4.

## Reviewed in this invocation

- 1225 catalog entries reviewed, including existing labels reused by changed callers; 151 values corrected.
- 70 full help topics reviewed and corrected: address-book and encryption-keys in every language, including older prose and all platform branches.
- English: 35 catalog entries and two full topics; seven catalog values corrected.
- Corrected conditional keyserver fallback, unavailable/publishing failure explanations, address-neutral key provenance, explicit contact-key advice and pending-key choice.
- Help now distinguishes storing a key from enabling encryption, explains saved Add Sender contacts and Windows’ first-ten-addresses limit. Older picture/ownership and key-sharing inaccuracies were also corrected.
- Existing access keys were retained. Whole dialog/menu scopes include shared controls; repeated instances of the same key-row action are implementation behavior.

## Static validation

All current catalogs and help topics are complete: 35 languages, 2135 files, 58345 catalog entries, 1925 topics and 5775 platform documents.
Fluent parsing, placeholders, all 5,000 selector structures/defaults, registered languages/topics, platform-filtered markup/references, 2730 mnemonic scopes and git diff --check passed.
All 34 Node language checkers produced only the exact expected removed-mark diagnostics (58548 total).
The 285 unmarked catalog entries and 155 help passages in the pre-baseline checker are all authenticated against reviewed IDs/full topics. No review marks remain.
All 560 historical localized example/reference differences are unchanged. Optional absent layout screenshots are omitted by the renderer; no broken reference is emitted.
Fetched origin/master matches the starting commit. No source drift, late language additions or unrelated work was found.
No tests, builds, GUI sessions, CI queries/workflows, release scripts or publication actions were run. Nothing was pushed.

Evidence: `build/i18n-round15-20261201`, including original inventory, versioned English freezes, worker manifests/ledgers, checker logs and late-arrival audit. Round 14 archives remain unchanged.
