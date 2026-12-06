# Housekeeping, remote pictures and Omarchy: plan

Written 2026-12-06 after the review of the project's state and of Omamail (https://huacnlee.github.io/omamail/), an
MIT-licensed mail app built for Omarchy. Three parts: the housekeeping the review recommended (A), the three ideas taken
from Omamail (B: pictures from the internet through the core, C: the Omarchy theme, D: Omarchy's mail keys), and the
research into Omarchy's plugins (E), which ended in a decision and needs no work beyond A1.

## Decisions taken (2026-12-06)

| Question | Decision |
| --- | --- |
| How to keep a message's pictures off the user's own network | The core fetches every allowed remote picture: resolves the name, refuses private and local addresses, connects to the address it checked, re-encodes the picture in Rust and serves it to the web view as it serves attachment previews. Not URL patterns in the filters. |
| How Linux follows an Omarchy theme | Automatically, when Appearance is System and the desktop is Omarchy. Light and Dark stay plain Adwaita. No new setting. |
| Omarchy's font | Not followed: colours only. The GTK font stays; messages keep View > Text Size. |
| Omarchy distribution | Keep omarchy-pkgs PR #3264 current with each release and add nothing else: no bar widget plugin, no OmaStore listing. |
| Proxies for remote pictures | The core uses the proxy the platform names (Windows' WinHTTP/IE setting, the Mac's System Settings, `https_proxy` and GNOME's proxy settings on Linux) and connects through it with CONNECT, still checking the address itself where it resolves the name. Only pictures; IMAP, SMTP and the rest are unchanged. |
| Ports for remote pictures | 80, 443, 8080 and 8443; a picture on any other port shows nothing. |
| Animated GIFs | The first frame, as attached GIFs. |
| Messages on Omarchy | All messages follow: with Dark Messages on, the dark rendering uses the theme's background and text colours (and its accent for links) in place of the app's own dark. With a light theme, or Dark Messages off, messages stay as today. |

## Defaults chosen (say if you want otherwise)

- Remote pictures: the system's resolver (not DNS-over-HTTPS, which is for finding mail servers); at most 5 redirects,
  each checked again; 10 MB and 30 s a picture, 60 MB a message, 6 at once; no cookies, no Referer, `Accept: image/*`;
  a memory cache only, as previews have; formats Rust can not read (AVIF, HEIC) show nothing.
- Omarchy keys: offered only on Omarchy 4 (its Lua `~/.config/hypr/bindings.lua`); Omarchy 3's `bindings.conf` is not
  edited.

## Open questions

None. The proxy question found while planning was decided on 2026-12-06 (the table above).

## A. Housekeeping

### A1. Omarchy PR #3264 to 0.27.1 (S, no app change)

The PR offers 0.26.0. Each release, and now: `scripts/arch-package.sh --release` for 0.27.1 if `dist/arch` lacks it,
copy `dist/arch/inbox-classic/PKGBUILD` into `build/omarchy-pkgs`, rebase on `omacom/omarchy-pkgs` master, rerun their
self-tests in an x86_64 Arch container (`pacman -Syu`, diffutils, python, git, jq, DisableSandbox), push to the fork
and bump the versions in the PR body. It waits in a queue of about 226 open package PRs; nothing to do about that.

### A2. Remove the merged worktrees (S, local only)

30 `../PostalExpress-*` worktrees belong to branches merged into master, and `PostalExpress-speed-old` is a detached
head. `git worktree remove` each (it refuses a dirty one: list those and ask, never `--force`), then `git worktree
prune` and delete the merged local branches. The translator's worktrees under `build/i18n-*` and the `i18n*` branches
stay (memory: translator-worktrees).

### A3. The Windows dark mode steps (M, test only)

`scripts/feature-map.mjs` lists `dark-2-written`, `dark-4-cards` and `secure-13-dark` as not yet shown on Windows: the
written message, the conversation's cards and an encrypted message, in dark mode. Add the steps to `scripts/ui-e2e.ps1`'s
dark pass (as the Mac's and Linux's tests take them), drop them from `notYet.windows`, review the screenshots as a UX
expert and fix what they show. Needs the build machine's desktop (`query user` Active); otherwise CI's `ui-e2e`
artifact, and the check logged in `build/windows-ux-pending.md`. One PR, `test(windows): the dark mode steps of the
other platforms`.

## B. Pictures from the internet through the core

### The problem

Once the user allows a message's pictures (Download Pictures, or a sender whose pictures always load), the web view
fetches every `http(s)` picture the HTML names: `app/src/webview.cpp` `IsRemoteImage` lets any image request through,
and the WebKit content rules on the Mac and Linux allow the same. A message can name `http://192.168.1.1/...`,
`http://localhost:8080/...` or `http://printer.local/...`, and the app requests them from inside the user's network:
probing which devices answer, or calling a router's or a local service's GET endpoints. A public name that resolves to
a private address does the same, so URL patterns can not close it.

It also leaves the one place where the web view decodes bytes a remote party chose: attachments, `cid:` and `data:`
pictures are all re-encoded by the core since the attachment preview plan, remote pictures are not.

### The design

- **Proxies, in `pe-net`** (`proxy.rs`): the platform's proxy for http and https, CONNECT through it, its own
  address never checked against the policy (the user chose it), the picture's name checked before it is sent.
- **Policy, in `pe-net`** (`address.rs`): a function that says whether an address may be reached. Refused: IPv4
  `0/8`, `10/8`, `100.64/10`, `127/8`, `169.254/16`, `172.16/12`, `192.0.0/24`, `192.0.2/24`, `192.168/16`,
  `198.18/15`, `198.51.100/24`, `203.0.113/24`, `224/4`, `240/4`; IPv6 `::`, `::1`, `fc00::/7`, `fe80::/10`,
  `ff00::/8`, documentation ranges, and the IPv4 address inside `::ffff:0:0/96`, `64:ff9b::/96` and `2002::/16`
  judged as IPv4. Names refused before resolving: `localhost` and `*.localhost`, `*.local`, `*.internal`, `*.lan`,
  `*.home.arpa`, names without a dot. A test for each row.
- **Fetching, in `pe-net`** (`http.rs` grows a picture request): resolve, refuse if any address is refused (a name
  with one private address among public ones is refused whole), connect to the checked address with the name for TLS
  and `Host`, follow redirects itself with each hop checked, HTTP/1.0 as today, the limits above.
- **The core** (`pe-core`, the reader worker): when a view is built with pictures allowed, `pe-html` gives each remote
  picture (`img src`, `srcset`'s first, `background`, `url()` in styles the CSS cleaner keeps) a token address
  `remote-N` beside the document, as attachment previews have. The worker fetches them, `pe-preview` decodes each with
  `image`'s limits (and `resvg` for SVG) and encodes the core's own PNG or JPEG, and the document's server answers
  `remote-N` with it once ready, or with nothing.
- **The apps**: `http:` and `https:` leave the CSP's `img-src` and every request filter for good: WebView2's filter on
  `*`, `pe_webkit_content_rules`, the editor's page. The three servers answer `remote-N` as they answer preview tokens.
- **Unchanged**: when pictures load (the bar, the trusted senders, encrypted parts only on a click and never remembered),
  what agents see, the print page (it takes the fetched pictures), and tracking: a picture the user allowed is still
  fetched, so the sender still sees that it was.

### PRs

1. **`feat(net): reach only public addresses for pictures`** (M, no UI): the policy, the picture request, the
   platform's proxy, tests on loopback servers with a test-only allowance for one port.
2. **`feat(core): the core fetches and redraws a message's remote pictures`** (M, no UI): tokens in `pe-html`,
   fetching on the reader worker, re-encoding in `pe-preview`, the memory cache, `Event`s as pictures arrive;
   `pe-core` tests that a private address is never requested and a redirect to one is refused.
3. **`feat: remote pictures through the core on all three`** (M): the servers, the filters, the CSP, the editor;
   the UI tests of all three get a step whose message names a picture on the harness's picture server (allowed by a
   test-only switch, as `--pin-certificate` is) and one on a private address that must not be requested
   (`pictures-9-local-refused`); `feature-map.mjs` entries; the help's `pictures-tracking` topic says pictures on the
   user's own network never load, in every language.

## C. The Omarchy theme on Linux

### What Omarchy gives

Omarchy 4.6 (`basecamp/omarchy`, branch `quattro`) writes the current theme to `~/.local/state/omarchy/current/theme/`.
Its `colors.toml` has `mode` (light or dark), `accent`, `selection`, `muted`, `background`, `dark_background`,
`darker_background`, `lighter_background`, `foreground` and its variants, and sixteen terminal colours. For GTK it only
sets `color-scheme` and `Adwaita` or `Adwaita-dark` (`omarchy-theme-set-gnome`), so GTK apps are plain Adwaita on a
themed desktop. Apps that look themed read `colors.toml` or a template Omarchy fills for them.

### The design

- **`pe-core/src/omarchy.rs`**: a pure function from the text of `colors.toml` (256 KB at most, parsed as TOML, each
  colour checked as `#rrggbb`) to a palette, and the foreground on the accent chosen for contrast. Tests with the
  themes Omarchy ships.
- **`linux/src/omarchy.rs`**: on Omarchy (the file exists and the session is Hyprland) and with Appearance System, a
  `GtkCssProvider` at application priority sets libadwaita's variables: `--accent-bg-color`, `--accent-color`,
  `--accent-fg-color`, `--window-bg-color`, `--window-fg-color`, `--view-bg-color`, `--view-fg-color`,
  `--headerbar-bg-color`, `--sidebar-bg-color`, `--popover-bg-color`, `--card-bg-color`, `--dialog-bg-color`, and the
  colour scheme from `mode`. A `GFileMonitor` on the theme folder and `theme.generation` applies a switch at once.
- **Our own drawing** follows: the conversation stack's cards, the list's unread and flag colours, the account status
  marks take the variables, not fixed colours. Checked one by one on screenshots.
- **Messages follow too**: with Dark Messages on, `pe-html`'s dark rendering takes the palette's background, text and
  accent (links) in place of its own dark colours; the Linux app passes the palette with each document. Plain text,
  HTML mail and the app's own cards alike. With a light theme or Dark Messages off, messages stay as today.
- **Not changed**: the font, Windows and the Mac.

### PR

**`feat(linux): follow the Omarchy theme`** (M): the above; the Linux UI test runs with a temporary state folder holding
Catppuccin's `colors.toml` (`omarchy-1-theme`), then switches it to Catppuccin Latte while the window is open
(`omarchy-2-theme-switched`), with a dark message in the reading pane in its colours; `feature-map.mjs` entries with `notYet` for Windows and the Mac ("Omarchy is Linux");
the help's appearance paragraph under `<!--os:linux-->`, in every language; screenshots of three real themes in the
Omarchy VM (`scripts/omarchy-vm.sh`), reviewed as a UX expert until nothing is left.

## D. Omarchy's mail keys

### What Omarchy gives

Omarchy 4 binds `Super+Shift+E` ("Email") and `Super+Shift+Alt+E` ("New email") to HEY's web app
(`default/hypr/bindings/regions/global.lua`). The user's own `~/.config/hypr/bindings.lua` replaces a default with
`o.rebind(keys, description, action)`; Hyprland reloads it when it changes.

### The design

- On Omarchy 4, Tools > Make Default Mail App (and its button in Preferences) asks once more after making the app the
  `mailto:` handler: "Open Inbox Classic with Super+Shift+E, and a new message with Super+Shift+Alt+E? These keys open
  HEY now." Use the Keys, or Not Now.
- Use the Keys writes one marked block at the end of `bindings.lua`:

  ```lua
  -- Inbox Classic: begin (Preferences can remove this block)
  o.rebind("SUPER + SHIFT + E", "Email", { launch = "inbox-classic", focus = "^com.inboxclassic.InboxClassic$" })
  o.rebind("SUPER + SHIFT + ALT + E", "New email", { launch = "inbox-classic mailto:" })
  -- Inbox Classic: end
  ```

  Written safely: only a regular file of the user's (a link is followed to its target, which must be the user's too),
  a backup beside it, the new text through a temporary file in the same folder and a rename. A block already there is
  replaced, never doubled.
- Preferences on Omarchy shows a row "Mail keys on Omarchy" with Use the Keys or Remove, which takes the block out and
  so gives the keys back to HEY.
- If `bindings.lua` already binds either key outside our block, the question names that and does not offer to change it.

### PR

**`feat(linux): Omarchy's mail keys open Inbox Classic`** (S to M): the block written and removed by tested pure
functions in `linux/src/hyprland.rs` (text in, text out), the question, the Preferences row; the Linux UI test edits a
`bindings.lua` in a temporary config folder (`omarchy-3-mail-keys`), removes it and checks the file is byte for byte
the original; checked in the Omarchy VM that the keys open the app and a new message; help in every language.

## E. Omarchy plugins: research and outcome

- `omarchy plugin add <git url>` (Omarchy 4's shell, built on Quickshell) only copies a repo with a `manifest.json` and
  QML into `~/.config/omarchy/plugins/<id>/`. It never runs an install hook and never asks for sudo, so a plugin can
  not install the app. Kinds: bar widget, panel, overlay, menu, service, bar. Listed at plugins.omarchy.org.
- Omamail's plugin is only a bar widget that opens the app, or its download page when it is missing; the app comes from
  a `curl | sh` installer. Omamail is also listed on OmaStore, a community store (23 stars) that installs portable
  tarballs from GitHub releases into `$HOME`; it ignores .deb and .rpm and takes only `usr/` from a `.pkg.tar.zst`,
  which breaks our `/usr/share` data.
- Our tray icon already shows in Omarchy's bar. **Decision**: keep omarchy-pkgs PR #3264 current (A1) and do nothing
  else.

## Order

A1 and A2 now (no review needed beyond the PR text for A1). Then B1, B2, B3 (security first), C, D, and A3 when the
build machine's desktop is free. Each PR the usual way: tests, the pre-commit checklist, CI watched, the feature map and
the help in every language, the UX review loop on screenshots. Feature board: none of the open posts match; no board
changes.
