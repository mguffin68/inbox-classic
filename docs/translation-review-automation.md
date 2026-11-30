# Automated English and translation review

Invoke this step from the local toolchain after feature changes reach master:

```sh
node /Users/andris/Projects/PostalExpress/scripts/review-translations.mjs
```

The command waits for the review, edits and local commits, then exits. It uses the installed Codex CLI and its existing login, model and reasoning settings. It does not open a chat window. No service, Git hook or recurring schedule is installed; the calling toolchain decides when to invoke it.

It fetches origin and fast-forwards a clean master checkout when possible, preserving existing local commits. It refuses another branch, a dirty checkout, an unfinished Git operation or diverged history. If the toolchain already synchronized the checkout, pass `--no-sync`.

The worker reviews changed English originals and all affected translations, including new languages and full affected help topics, using the repository glossary and help format. It reads caller code to check meaning and uses parallel language agents when available. It keeps resumable review records and checks late changes. English editing and the current repository guidance are explicitly authorized; the missing historical Downloads guide is not required.

The worker commits reviewed content, sets REVIEWED to that concrete commit, verifies zero remaining review items, and commits the completed round records separately. It is instructed not to push or run tests, builds, GUI sessions, CI or release commands. Static translation checks are part of the job. Successful return does not imply independent native-speaker approval.

## Calling it from a toolchain

```sh
node scripts/review-translations.mjs --no-sync > build/translation-review-result.json
```

Use the process exit status to decide whether to continue. stdout is one JSON result; progress goes to stderr. Do not pipe into a command that hides a nonzero exit. `--help` prints usage instead of JSON.

| Exit | Meaning |
| --- | --- |
| 0 | Complete and committed, or source inputs unchanged since a completed review |
| 2 | Preflight, Git, configuration or command error |
| 3 | Codex failed, was blocked, or returned unresolved work |
| 4 | Completion verification failed |
| 75 | Another invocation holds the review lock |
| 124 | Job time limit reached |
| 130 / 143 | Interrupted by SIGINT / SIGTERM |

Result fields include `status`, `summary`, `commits`, `head`, `reviewed_baseline`, `exit_code` and `run_directory` where available. Worker results also report reviewed languages and counts. A no-op exits without spending a model turn when all source inputs match a completed review. Caller changes under core, app, Mac, Linux and installer paths also trigger review, even if the catalogs themselves did not change. Unrelated documentation and review metadata do not.

The runner independently verifies the branch, clean checkout, preserved history, changed paths in every new commit, completed/archived state, REVIEWED baseline, zero pending/unmarked translations, registered languages and structural checker output. Known missing-draft-mark diagnostics are accepted only in their exact form; other diagnostics fail the job. A successful Codex process or its final message alone is insufficient.

## Configuration

Requires Node.js, Git, and a current Codex CLI supporting `exec`, `--approve-for-me`, `--json` and `--output-schema`. The launcher is intended for macOS/Linux. Authenticate Codex once using its normal login before using it unattended. It uses `codex` on PATH, falling back to `~/.local/bin/codex`; override with `--codex /path/to/codex` or `CODEX_BINARY`.

```sh
node scripts/review-translations.mjs --dry-run
node scripts/review-translations.mjs --force --no-sync
node scripts/review-translations.mjs --repo /path/to/PostalExpress --profile my-profile --timeout-minutes 240
```

`--dry-run` checks the checkout and prints the planned command without fetching, writing logs, launching Codex or editing anything. `--force` starts the worker even when source inputs are unchanged; it still must not manufacture edits. `--model` optionally overrides the configured model. The default time limit is six hours, including validation; the maximum is 24 hours.

Codex runs with a workspace sandbox and [automatic approval review](https://learn.chatgpt.com/docs/sandboxing/auto-review), not unrestricted access. It uses [noninteractive execution](https://learn.chatgpt.com/docs/non-interactive-mode), persistent session logs and a structured final response. A denied approval or unavailable authentication makes the job fail rather than wait for a person or bypass the restriction. Use a checkout dedicated to the toolchain, and avoid editing it while the job runs.

## Logs and recovery

Each invocation writes to ignored `build/translation-review-runs/<timestamp>-<id>/`:

- `input.json` and `prompt.md`: source commit, baseline, options and worker instructions.
- `events.jsonl`: Codex events, including its session identifier and detailed progress.
- `worker-stderr.log` and `worker-result.json`: worker diagnostics and final response.
- `final-baseline-check.log`, `language-*.log` and `diff-check.log`: independent validation when a worker ran.
- `result.json`: the launcher's final outcome, also copied to `build/translation-review-runs/latest.json`.

Successful runs also update `build/translation-review-runs/last-success.json`. This source checkpoint avoids repeating a review when caller changes were already examined and needed no wording edits. It is used only while the baseline still matches, the archived round is complete, and no further source inputs changed; `--force` bypasses it.

Failures preserve edits, commits, pending review records and logs. They do not reset, stash, retry endlessly or advance REVIEWED to hide unfinished work. Resolve the reported issue before retrying. If partial edits remain, use the saved Codex session and review records to finish them before another clean-start invocation; the runner will not automatically adopt unrelated dirty work.

The lock is `build/translation-review-runs/lock/owner.json`, with the owning PID and start time. Normal exit, timeout and handled cancellation release it after the worker stops. A machine crash or SIGKILL can leave a stale lock: verify its process and any child worker have stopped before removing the lock directory. Never remove an active lock.

The prompt and response schema live beside the runner in `scripts/review-translations.prompt.md` and `scripts/review-translations.schema.json`. They are versioned with the toolchain. Generated logs and review reports stay uncommitted.
