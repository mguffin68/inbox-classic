#!/usr/bin/env node
// Unattended local review entry point. See docs/translation-review-automation.md.
import { spawn, spawnSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { closeSync, existsSync, mkdirSync, openSync, readFileSync, readdirSync, realpathSync, rmdirSync, unlinkSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const scriptDir = dirname(fileURLToPath(import.meta.url));
const options = { repo: resolve(scriptDir, '..'), codex: process.env.CODEX_BINARY || 'codex', timeout: 360, sync: true };
const help = `Usage: node scripts/review-translations.mjs [options]

Review/edit English and translations, commit to local master, then exit. Never push.
  --repo DIR              Inbox Classic checkout (default: this script's repository)
  --codex FILE            Codex executable (or CODEX_BINARY)
  --model MODEL           Override the configured Codex model for this invocation
  --profile NAME          Use a Codex configuration profile
  --no-sync               Toolchain already synced master; do not fetch/fast-forward
  --force                 Start the worker even if the source inputs are unchanged
  --timeout-minutes N     Whole-job limit (default: 360)
  --dry-run               Show preflight and command; no fetch, edits, worker or commits
  --help                  Show this help

JSON result on stdout; progress on stderr. Details: docs/translation-review-automation.md`;
let runDir, lockDir, lockToken, child, deadline, killTimer, heartbeat, interrupted, startingCommit;
let result = { status: 'failed', summary: '', commits: [], pushed: false };
let exitCode = 2;
const say = message => process.stderr.write(`[translation-review] ${message}\n`);
const read = path => readFileSync(join(options.repo, path), 'utf8');
const fail = (message, code = 2) => { throw Object.assign(new Error(message), { code }); };
const json = (path, value) => writeFileSync(path, JSON.stringify(value, null, 2) + '\n');

function command(program, args, { log, accept = [0] } = {}) {
    if (interrupted) fail(`Job interrupted (${interrupted}).`, exitCode);
    const remaining = deadline ? deadline - Date.now() : 120000;
    if (remaining <= 0) fail('Job timed out.', 124);
    const run = spawnSync(program, args, { cwd: options.repo, encoding: 'utf8', timeout: program === 'git' ? Math.min(remaining, 120000) : remaining, maxBuffer: 64 * 1024 * 1024 });
    if (log) writeFileSync(join(runDir, log), (run.stdout || '') + (run.stderr || ''));
    if (run.error || !accept.includes(run.status)) {
        const detail = log ? `See ${join(runDir, log)}` : (run.stderr || '').trim().slice(-1600);
        fail(`${program} ${args[0]} failed: ${run.error?.message || `exit ${run.status}`}. ${detail}`, run.error?.code === 'ETIMEDOUT' ? 124 : 2);
    }
    return run;
}
const git = (...args) => command('git', args).stdout.trim();
const ancestor = (a, b) => command('git', ['merge-base', '--is-ancestor', a, b], { accept: [0, 1] }).status === 0;

function cleanMaster() {
    if (git('branch', '--show-current') !== 'master') fail('The checkout must already be on master. No branch was switched.');
    if (git('status', '--porcelain', '--untracked-files=normal')) fail('The checkout has uncommitted work. Preserve/finish it before retrying; nothing was stashed or discarded.');
    for (const name of ['MERGE_HEAD', 'CHERRY_PICK_HEAD', 'REVERT_HEAD', 'rebase-merge', 'rebase-apply']) {
        if (existsSync(resolve(options.repo, git('rev-parse', '--git-path', name)))) fail(`Git operation in progress: ${name}.`);
    }
}

function completedState() {
    const state = JSON.parse(read('docs/translation-review-state.json'));
    const baseline = read('core/locales/REVIEWED').trim();
    if (state.status !== 'complete' || !state.pending || Object.keys(state.pending).length || !state.english_pending || Object.keys(state.english_pending).length) return false;
    if (state.reviewed_content_commit !== baseline || state.reviewed_baseline !== baseline || !ancestor(baseline, 'HEAD')) return false;
    if (!Number.isInteger(state.round)) return false;
    for (const suffix of ['state.json', 'progress.md']) {
        const archive = `docs/translation-review-round${state.round}-${suffix}`;
        if (!existsSync(join(options.repo, archive)) || read(archive) !== read(`docs/translation-review-${suffix}`)) return false;
    }
    return true;
}

function sourceChanges(from = read('core/locales/REVIEWED').trim()) {
    if (!ancestor(from, 'HEAD')) fail('The recorded source commit is not an ancestor of master; inspect the review history.');
    return git('diff', '--name-only', from, 'HEAD', '--', 'core', 'app', 'mac', 'linux', 'installer',
        'scripts/check-language.mjs', 'scripts/i18n-review.mjs', 'scripts/languages.sh', 'scripts/build-sign-in-buttons.sh')
        .split('\n').filter(path => path && path !== 'core/locales/REVIEWED');
}

function codexArgs() {
    const args = ['--no-daemon', 'exec', '--approve-for-me', '--color', 'never', '--json', '-C', options.repo,
        '--output-schema', join(scriptDir, 'review-translations.schema.json'), '-o', join(runDir || '<run-directory>', 'worker-result.json')];
    if (options.model) args.push('--model', options.model);
    if (options.profile) args.push('--profile', options.profile);
    return [...args, '-'];
}

function stop(signal, code) {
    if (interrupted) return;
    interrupted = signal;
    exitCode = code;
    say(`Stopping: ${signal}; preserving edits and logs.`);
    if (!child?.pid) return;
    const send = sig => { try { process.kill(-child.pid, sig); } catch (error) { if (error.code !== 'ESRCH') child.kill(sig); } };
    send('SIGTERM');
    killTimer = setTimeout(() => send('SIGKILL'), 10000);
}

async function worker(prompt) {
    const output = openSync(join(runDir, 'events.jsonl'), 'a');
    const errors = openSync(join(runDir, 'worker-stderr.log'), 'a');
    try {
        return await new Promise((resolveWorker, reject) => {
            child = spawn(options.codex, codexArgs(), { cwd: options.repo, detached: true, stdio: ['pipe', output, errors] });
            child.once('error', reject);
            child.stdin.on('error', error => { if (error.code !== 'EPIPE') stop(`stdin error: ${error.message}`, 3); });
            child.once('close', (code, signal) => { clearTimeout(killTimer); child = null; resolveWorker({ code, signal }); });
            child.stdin.end(prompt);
        });
    } finally { closeSync(output); closeSync(errors); }
}

function allowedPath(path) {
    return /^core\/locales\/[^/]+\/[^/]+\.ftl$/.test(path) || ['core/locales/GLOSSARY.md', 'core/locales/REVIEWED', 'core/crates/pe-html/help/FORMAT.md',
        'installer/languages.nsh', 'app/res/sign-in-buttons.rc', 'linux/data/com.inboxclassic.InboxClassic.desktop',
        'linux/data/com.inboxclassic.InboxClassic.metainfo.xml'].includes(path) ||
        /^core\/crates\/pe-html\/help\/[^/]+\/[^/]+\.html$/.test(path) ||
        /^docs\/translation-review-(?:round\d+-)?(?:state\.json|progress\.md)$/.test(path) ||
        /^app\/res\/brands\/(?:google|microsoft)-sign-in(?:-dark)?(?:\.[A-Za-z-]+)?\.png$/.test(path);
}

function validate(report) {
    if (!['complete', 'no_changes'].includes(report.status) || !Array.isArray(report.unresolved) || report.unresolved.length || report.pushed !== false || report.tests_run !== false) {
        fail(`Worker did not complete: ${report.summary || 'invalid result'} ${JSON.stringify(report.unresolved || [])}`, 3);
    }
    cleanMaster();
    const reviewedHead = git('rev-parse', 'HEAD');
    if (!ancestor(startingCommit, 'HEAD')) fail('The worker rewrote the starting history.', 4);
    const commits = git('rev-list', '--reverse', `${startingCommit}..HEAD`).split('\n').filter(Boolean);
    if ((report.status === 'no_changes' && commits.length) || (report.status === 'complete' && !commits.length)) fail('Worker status does not match the commits created.', 4);
    for (const commit of commits) {
        if (git('rev-list', '--parents', '-n', '1', commit).split(' ').length !== 2) fail('Unexpected merge commit in review output.', 4);
        const paths = command('git', ['diff-tree', '--no-commit-id', '--name-only', '-r', '-z', commit]).stdout.split('\0').filter(Boolean);
        const outside = paths.filter(path => !allowedPath(path));
        if (outside.length) fail(`Review commit changes files outside its scope: ${outside.join(', ')}`, 4);
    }
    if (!completedState()) fail('Review state or baseline is incomplete.', 4);
    command('git', ['diff', '--check', `${startingCommit}..HEAD`], { log: 'diff-check.log' });
    const check = command(process.execPath, ['scripts/i18n-review.mjs', '--check'], { log: 'final-baseline-check.log' });
    if (check.stdout.trim() !== '0 messages and 0 help passages wait for a review; 0 new or changed without a mark') fail('Review marks or unmarked changes remain.', 4);
    const languages = readdirSync(join(options.repo, 'core/locales'), { withFileTypes: true }).filter(entry => entry.isDirectory()).map(entry => entry.name).sort();
    const source = read('core/crates/pe-i18n/src/lib.rs').match(/pub const LANGUAGES:[\s\S]*?= &\[([\s\S]*?)\];/);
    if (!source) fail('Cannot read the registered language list.', 4);
    const registered = [...source[1].matchAll(/\("([^"]+)",/g)].map(match => match[1]).sort();
    if (JSON.stringify(registered) !== JSON.stringify(languages)) fail('Registered languages and catalogs differ.', 4);
    for (const language of languages.filter(code => code !== 'en')) {
        const check = command(process.execPath, ['scripts/check-language.mjs', language], { accept: [0, 1], log: `language-${language}.log` });
        const lines = (check.stdout + check.stderr).trim().split('\n').filter(Boolean);
        const mark = new RegExp(`^core/locales/${language}/[a-z]+\\.ftl:\\d+: [A-Za-z][A-Za-z0-9_-]* has no "# review: new" above it$`);
        const topic = new RegExp(`^core/crates/pe-html/help/${language}/[a-z0-9-]+\\.html: not wholly inside <!--review--> \\.\\.\\. <!--/review-->$`);
        const diagnostics = lines.filter(line => mark.test(line) || topic.test(line));
        if (!diagnostics.length || lines.length !== diagnostics.length + 1 || lines.at(-1) !== `${diagnostics.length} problems in ${language}` || check.status !== 1) {
            fail(`Unexpected structural checker result for ${language}; see language-${language}.log.`, 4);
        }
    }
    cleanMaster();
    if (git('rev-parse', 'HEAD') !== reviewedHead) fail('Master changed during validation; retry after inspecting the concurrent work.', 4);
    return commits;
}

try {
    for (let i = 2; i < process.argv.length; i++) {
        const arg = process.argv[i];
        if (arg === '--help' || arg === '-h') { process.stdout.write(help + '\n'); process.exit(0); }
        if (['--dry-run', '--force', '--no-sync'].includes(arg)) { options[arg === '--dry-run' ? 'dryRun' : arg === '--force' ? 'force' : 'sync'] = arg !== '--no-sync'; continue; }
        const key = { '--repo': 'repo', '--codex': 'codex', '--model': 'model', '--profile': 'profile', '--timeout-minutes': 'timeout' }[arg];
        if (!key || !process.argv[i + 1] || process.argv[i + 1].startsWith('--')) fail(`Unknown option or missing value: ${arg}`);
        options[key] = process.argv[++i];
    }
    options.timeout = Number(options.timeout);
    if (!Number.isFinite(options.timeout) || options.timeout <= 0 || options.timeout > 1440) fail('--timeout-minutes must be positive and no greater than 1440.');
    options.repo = realpathSync(resolve(options.repo));
    if (git('rev-parse', '--show-toplevel') !== options.repo) fail('--repo must be the checkout root.');
    if (!existsSync(join(options.repo, 'core/locales/en/app.ftl'))) fail('This is not an Inbox Classic checkout.');
    if (options.codex === 'codex' && spawnSync('codex', ['--version']).error?.code === 'ENOENT') {
        const installed = join(homedir(), '.local/bin/codex');
        if (existsSync(installed)) options.codex = installed;
    }
    cleanMaster();
    if (options.dryRun) {
        result = { status: 'dry_run', summary: 'Preflight passed; no worker, fetch, edits or commits performed.', repo: options.repo,
            sync: options.sync, command: [options.codex, ...codexArgs()], timeout_minutes: options.timeout, pushed: false };
        exitCode = 0;
    } else {
        const root = join(options.repo, 'build/translation-review-runs');
        mkdirSync(root, { recursive: true });
        lockDir = join(root, 'lock');
        try { mkdirSync(lockDir); } catch (error) { if (error.code === 'EEXIST') fail(`Another review owns ${lockDir}. Inspect its owner.json and logs before removing a stale lock.`, 75); throw error; }
        lockToken = randomUUID();
        json(join(lockDir, 'owner.json'), { pid: process.pid, token: lockToken, started_at: new Date().toISOString() });
        runDir = join(root, `${new Date().toISOString().replaceAll(':', '-')}-${lockToken.slice(0, 8)}`);
        mkdirSync(runDir);
        say(`Logs: ${runDir}`);
        deadline = Date.now() + options.timeout * 60000;
        const timeout = setTimeout(() => stop('timeout', 124), options.timeout * 60000);
        heartbeat = setInterval(() => say('Review job is running; detailed progress is in events.jsonl.'), 60000);
        process.on('SIGINT', () => stop('SIGINT', 130));
        process.on('SIGTERM', () => stop('SIGTERM', 143));
        try {
            if (options.sync) {
                say('Fetching origin and checking master.');
                command('git', ['fetch', 'origin'], { log: 'fetch.log' });
                if (!ancestor('origin/master', 'HEAD')) {
                    if (!ancestor('HEAD', 'origin/master')) fail('master and origin/master have diverged; reconcile them before retrying.');
                    command('git', ['-c', 'core.hooksPath=/dev/null', 'merge', '--ff-only', 'origin/master'], { log: 'sync.log' });
                }
            }
            cleanMaster();
            startingCommit = git('rev-parse', 'HEAD');
            const changes = sourceChanges();
            json(join(runDir, 'input.json'), { repo: options.repo, starting_commit: startingCommit, baseline: read('core/locales/REVIEWED').trim(), changed_inputs: changes, options });
            let unchangedSinceSuccess = false;
            const checkpoint = join(root, 'last-success.json');
            if (existsSync(checkpoint)) {
                try {
                    const previous = JSON.parse(readFileSync(checkpoint, 'utf8'));
                    unchangedSinceSuccess = previous.exit_code === 0 && /^[0-9a-f]{40,64}$/.test(previous.head || '') &&
                        previous.reviewed_baseline === read('core/locales/REVIEWED').trim() && ancestor(previous.head, 'HEAD') && !sourceChanges(previous.head).length;
                } catch { /* An unreadable or obsolete checkpoint never suppresses a review. */ }
            }
            if (!options.force && completedState() && (!changes.length || unchangedSinceSuccess)) {
                result = { status: 'no_changes', summary: 'No source inputs changed since the completed review; no worker or commits needed.', commits: [], pushed: false };
            } else {
                const capabilities = command(options.codex, ['exec', '--help']).stdout;
                for (const flag of ['--approve-for-me', '--output-schema', '--json']) if (!capabilities.includes(flag)) fail(`Installed Codex does not support ${flag}. Update Codex before retrying.`);
                const context = { repository: options.repo, starting_commit: startingCommit, reviewed_baseline: read('core/locales/REVIEWED').trim(), runner_log_directory: runDir };
                const prompt = readFileSync(join(scriptDir, 'review-translations.prompt.md'), 'utf8') + '\nInvocation context:\n' + JSON.stringify(context, null, 2) + '\n';
                writeFileSync(join(runDir, 'prompt.md'), prompt);
                say('Starting Codex review with automatic approvals; no tests or push authorized.');
                const ended = await worker(prompt);
                if (interrupted) fail(`Job stopped: ${interrupted}. Partial work was preserved.`, exitCode);
                if (ended.code !== 0) fail(`Codex failed (${ended.code ?? ended.signal}); see worker-stderr.log and events.jsonl. Partial work was preserved.`, 3);
                const report = JSON.parse(readFileSync(join(runDir, 'worker-result.json'), 'utf8'));
                say('Verifying commits, review baseline and structural checks.');
                result = { ...report, commits: [] };
                result.commits = validate(report);
            }
            cleanMaster();
            result.head = git('rev-parse', 'HEAD');
            if (result.status === 'no_changes' && result.head !== startingCommit) fail('Master changed during a no-change run.', 4);
            result.reviewed_baseline = read('core/locales/REVIEWED').trim();
            exitCode = 0;
        } finally { clearTimeout(timeout); }
    }
} catch (error) {
    exitCode = Number.isInteger(error.code) ? error.code : 2;
    result = { ...result, status: 'failed', summary: error.message };
    say(error.message);
} finally {
    clearInterval(heartbeat);
    clearTimeout(killTimer);
    result = { ...result, exit_code: exitCode, run_directory: runDir || null };
    if (runDir) {
        json(join(runDir, 'result.json'), result);
        json(join(dirname(runDir), 'latest.json'), result);
        if (exitCode === 0) json(join(dirname(runDir), 'last-success.json'), result);
    }
    if (lockToken) {
        try {
            if (JSON.parse(readFileSync(join(lockDir, 'owner.json'), 'utf8')).token === lockToken) {
                unlinkSync(join(lockDir, 'owner.json')); rmdirSync(lockDir);
            }
        } catch (error) { say(`Lock cleanup needs attention: ${error.message}`); }
    }
    process.stdout.write(JSON.stringify(result) + '\n');
    process.exitCode = exitCode;
}
