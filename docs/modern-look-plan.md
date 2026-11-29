# Classic and Modern looks on Windows

The Windows app gets a choice of two looks, set in Tools > Options:

- **Classic**: today's app, unchanged. Common Controls 5, 3D edges, the Outlook Express gray.
- **Modern**: the same windows, layout, menus and words, drawn the way Windows 11 draws its own apps: themed common controls, flat panes with thin lines, the accent color for selection, Mica in the title bar, rounded corners, and a dark mode that follows Windows.

The Mac and Linux apps already look native to their systems and do not change.

## Decisions

1. **The default.** New installs start in Modern. Anyone who used the app before the setting existed keeps Classic.
2. **Dark mode is in the first release.** Modern follows Windows' light or dark app mode, live, through the undocumented uxtheme calls that Explorer, Notepad++ and others rely on, with a check of the Windows build number. Classic stays light.
3. **The parts the app draws itself are restyled too.** This covers the conversation stack, the folder bar, the header bands, the sunken wells and the owner-drawn buttons, so Modern reads as one look instead of new controls next to 3D edges.
4. **Switching looks takes a restart.** Changing the look asks Restart Now or Later, the way changing the language does. The Common Controls version is fixed when a window is created, so switching live would mean rebuilding every window. Following Windows' dark mode inside Modern is live.

## How the look is chosen at start

- The exe's manifest stays as it is, without Common Controls 6, so Classic needs nothing new.
- A second manifest resource (`app/res/modern.manifest`, with the dependency on `Microsoft.Windows.Common-Controls` 6.0.0.0) is linked in under its own resource id.
- In Modern, `wWinMain` calls `CreateActCtxW` on that resource (`ACTCTX_FLAG_RESOURCE_NAME_VALID | ACTCTX_FLAG_HMODULE_VALID`) and `ActivateActCtx` on the window thread, before `InitCommonControlsEx` and before any window is created. The context stays active for the life of the process.
    - Activation contexts are per thread, so check that every window is created on the window thread. A window created elsewhere would come out Classic. A debug assertion in `CreateChild` can catch that.
- The look is read once, at start, like the language. It is stored as the text preference `Look` (`classic` or `modern`).
    - **Migration:** when `Look` is missing, write `classic` if the app has run before (a `WindowPlace` preference or any account in the store), and `modern` otherwise. The value is written at once, so the decision is made one time only.
    - A `--look classic|modern` command-line switch overrides the preference for the UI test, next to `--store` and `--memory-passwords`.

## The setting

- `core/settings.toml`: a new `appearance` group at the top of the General page, with the setting `look`: `kind = "choice"`, `platforms = ["windows"]`, its note the restart note (`ui-restart-note`), and choices Classic and Modern.
    - The generated Mac and Linux tables filter by platform, so those apps are unaffected. Check whether `scripts/check-shells.sh` reacts to a change of `settings.toml` alone. If it does, the PR carries `shells: partial` with the reason: the Mac and Linux look native already.
- `app/src/options.cpp`: the new case in `AddSetting`'s switch, plus the same restart question as the language (`state.restart`). Rename that question's helper so it serves both.
- `dark_messages` (now `platforms = ["mac", "linux"]`) gains `windows`. On Windows it shows and acts only in Modern, and is disabled in Classic with a note.
- New catalog strings: the group title, the label, and the names Classic and Modern, in every language, marked for review.

## The palette: one place for colors and edges

Today the self-drawn code calls `GetSysColor`, `GetSysColorBrush` and `DrawEdge` directly in about 25 files, most of them in `stack.cpp` (31), `mailbox.cpp` (39), `ui.cpp` (23) and `main.cpp`. These calls go through a small layer instead:

- `app/src/look.h` and `look.cpp`:
    - `enum class Look { Classic, Modern }` and `bool Dark()`.
    - A `Palette` of named roles: window, face, text, gray text, line, hot row, selected row, selected text, accent, band, well.
    - `Classic` fills the roles from `GetSysColor`, so Classic draws exactly as today. That is checked with screenshots against master.
    - `Modern` fills them from Windows 11's values in light and in dark, with the accent from `UISettings` (or `DwmGetColorizationColor`) and the high contrast colors from `GetSysColor` when high contrast is on.
    - `Frame(dc, rect, kind)` stands in for `DrawEdge`: the 3D edge in Classic, and a one-pixel line or a rounded rectangle in Modern.
- The palette is rebuilt on `WM_SETTINGCHANGE` ("ImmersiveColorSet") and `WM_SYSCOLORCHANGE`, and every window is invalidated.
- The calls move over file by file, mechanically, with no change of behavior in Classic. This is the largest part of the diff, but each step is easy to review.

## Modern, part by part

**Window frame**

- `DWMWA_SYSTEMBACKDROP_TYPE` set to `DWMSBT_MAINWINDOW` (Mica in the title bar) on the main window and message windows, and `DWMSBT_TRANSIENTWINDOW` on dialogs.
- `DWMWA_USE_IMMERSIVE_DARK_MODE` follows `Dark()`.
- Rounded corners come from Windows 11 by itself. Popups get `DWMWCP_ROUNDSMALL`.
- On Windows 10 these attributes are refused, and nothing else changes.

**Common controls**

- The folder tree and message list: `SetWindowTheme(L"Explorer")`, plus `TVS_EX_DOUBLEBUFFER`, `TVS_EX_FADEINOUTEXPANDOS` and no tree lines in the tree, and `LVS_EX_DOUBLEBUFFER` in the list. The list's custom draw keeps unread rows in bold and the flags, with colors from the palette.
- The toolbar: flat, with hover the way Explorer's command bar shows it. Keep `TBSTYLE_FLAT` and use 32-bit image lists with alpha (see Icons).
- Edit fields, combo boxes, buttons, check boxes, tabs, progress bars and scroll bars come themed with Common Controls 6 and need nothing more in light mode.
- Task dialogs become possible. Message boxes stay as they are for now.

**Fonts**

- Segoe UI Variable Text where it exists (Windows 11), and Segoe UI otherwise, for the UI font in Modern. `core::WindowsFont()` still wins for the languages that need their own font.
- The folder bar's bold title follows the same rule.

**Self-drawn parts**

- **Folder bar:** today white on dark gray, Outlook Express style. In Modern it is the folder's name in semibold on the window color, with a line under it.
- **Conversation stack (`stack.cpp`):** today etched header bands and sunken white wells on gray. In Modern each message is a card with a 1 px line and a 4 px radius on the window color, the hot row a light tint, and no accent except on selection. This follows the rules of the Mac and Linux stacks (#271, #273).
- **Header bands and the security bar:** flat with a line under them instead of etched.
- **Splitters:** one-pixel lines with a wider hit area, no raised bars.
- **Owner-drawn link buttons (`ui.cpp`):** the accent color for links instead of `COLOR_HOTLIGHT`, and no underline until hover.

**Icons**

- `scripts/build-icons.sh` adds 32-bit PNG strips with alpha next to today's strips drawn over a background. It makes one set for light and one for dark, the dark set with Fluent's light glyph color.
- Classic keeps today's strips, so it is unchanged. Modern loads the alpha strips into `ILC_COLOR32` image lists, which work only with Common Controls 6.
- Check them on screenshots at 100, 150 and 200 percent.

**Web views (reading pane, editor, help)**

- `pe-html/src/dark.rs` says "Windows never does". In Modern dark with `dark_messages` on, Windows calls `pe_set_dark(true)` as the Mac and Linux do. Re-render the open document when the mode changes.
- `preview.cpp` lines 150 and 626 keep the labels and documents white "also when Windows uses dark mode". In Modern dark they follow the palette.
- Set the WebView2 controller's `DefaultBackgroundColor` from the palette, so no white flash shows before a document paints.
- The editor (`pe-html/src/editor.rs`) and help documents already know dark (`dark` appears in both). Check that they follow, and add their dark CSS where it is missing, in Rust.

## Dark mode (Modern only)

The documented parts are the title bar (DWM) and the web views. Everything else needs uxtheme's unnamed exports, loaded by ordinal with `GetProcAddress`, and is turned on only on known Windows 10 1809+ and Windows 11 builds:

- `SetPreferredAppMode(AllowDark)` (ordinal 135) at start, `AllowDarkModeForWindow` (133) on each top-level window, and `RefreshImmersiveColorPolicyState` (104) and `FlushMenuThemes` (136) when the mode changes. This gives dark popup menus, context menus and scroll bars.
- `SetWindowTheme(L"DarkMode_Explorer")` on the tree, list, toolbar and scroll bars; `L"DarkMode_CFD"` on edit fields and combo boxes; and `L"ItemsView"` on the list view header, plus header custom draw for its text color.
- **The menu bar** stays light even in dark mode. It is drawn through the undocumented `WM_UAHDRAWMENU` and `WM_UAHDRAWMENUITEM` messages (0x91 and 0x92), as Notepad++ does, in `look.cpp`.
- **Check boxes, radio buttons and group boxes** keep black text in a dark theme. Their text color comes from `WM_CTLCOLORSTATIC` and `WM_CTLCOLORBTN` from the palette, and group boxes are drawn by the app.
- **Tabs in Options** (property sheet) are drawn by the app in dark.
- **The status bar and rebar** use custom draw from the palette.
- All of this lives in `look.cpp` behind `Dark()`. No other file knows about ordinals.
- If any ordinal is missing, Modern stays light, logs why, and the dark-mode note in Options says so.

## Order of work (pull requests)

Each PR keeps Classic looking exactly as it does on master, which is checked by comparing the UI test's Classic screenshots with master's.

1. **The palette.** Add `look.h` and `look.cpp` with the Classic palette only, and move the `GetSysColor`, `GetSysColorBrush` and `DrawEdge` calls of the self-drawn code onto it. No visible change.
2. **The setting and Modern light.** Add the setting, migration, `--look`, activation context, Explorer themes, fonts, the frame, and the Modern palette for the self-drawn parts. Include the alpha icon strips.
3. **Dark mode.** Add the uxtheme layer, the menu bar, check boxes and group boxes, tabs, the status bar, and the web views (`dark_messages` on Windows).
4. **Homepage.** Refresh the Windows screenshots in Modern, and possibly show both looks.

Each PR carries its own tests, help and translations (below), and the Fider post is updated at each step.

## Tests

- `scripts/ui-e2e.ps1` runs in Modern, the new default, and passes `--look modern`.
- A second, short pass runs with `--look classic`: start, the main window with a conversation open, Options, and compose. It only takes screenshots, so it is quick, and it guards Classic.
- A third pass in Modern dark switches the user's app mode in the registry (`AppsUseLightTheme` = 0), takes the same screenshots, and sets it back. Check that the build machine's session can do this unattended.
- Add the steps to `scripts/ui-e2e/SCENARIO.md` and the feature to `scripts/feature-map.mjs` (Windows only; `notYet` is not needed for the Mac and Linux, as the feature is not theirs).
- Unit tests where there is logic: the migration rule, and the palette roles in each look and mode, in a small test exe or by checking the computed colors.
- Review each screenshot as the UX review loop does, at 100 and 150 percent, light and dark, and in high contrast once.

## Help

- The Options topic of every language describes the look setting in a part only for Windows.
- The Options screenshots or descriptions that show the classic look are updated where they mention it.
- Translations are marked for review.

## Risks

- **Undocumented uxtheme ordinals** could change in a Windows update. Everything stays behind a build check and a fallback to light. The same calls are used by Notepad++, Explorer++ and many others, so a break would be widely noticed and quickly worked around.
- **Windows created off the window thread** would miss the activation context. The assertion in `CreateChild` catches this in debug builds.
- **The size of step 1** (about 200 call sites). It is mechanical, Classic screenshots guard it, and it pays for itself, because a third look or a high-contrast fix later is then a change to one file.
- **ESET on the build machine** has deleted the UI test's `Add-Type` helpers before. The dark pass should change the registry with `reg.exe`, not new PowerShell types.

## Not in this plan

- **Per-monitor DPI.** Today `Scale()` uses one DPI for the whole process (`dpiAware=true`, system DPI), so windows blur on a second screen with different scaling. This is worth doing in both looks, but it is its own change: every `Scale()` call needs the window's DPI. Plan it next.
- **Mica behind the client area.** The panes paint opaque with GDI, so Mica shows only in the title bar. Making the panes transparent would mean moving their painting to Direct2D or DirectComposition. That is not worth it for this.
- **WinUI 3.** It was considered and not chosen: a rewrite, DLLs next to the exe, and the Classic look lost.
