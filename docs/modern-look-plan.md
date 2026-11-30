# The Windows look: Windows 11

The Windows app keeps the Outlook Express layout (folders, list, reading pane, the same menus and words) and is drawn the way Windows 11 draws its own apps: themed common controls, a slim command bar, flat panes with one-pixel lines, the accent color for selection and links, rounded corners, and later a dark mode that follows Windows. The Mac and Linux apps already look native to their systems and do not change.

## Decisions

1. **One look.** The app is a few weeks old and has no existing users, so Windows is Windows 11 style only. The earlier plan of a Classic look (Common Controls 5, 3D edges, the Outlook Express gray) beside a Modern one was dropped, with its setting, its restart question and its migration rule.
2. **Dark mode is in the first release** (step 3). It follows Windows' light or dark app mode, live, through the undocumented uxtheme calls that Explorer, Notepad++ and others rely on, with a check of the Windows build number.
3. **The parts the app draws itself match the controls.** The conversation stack, the header, the information bars, the status bar, the owner-drawn buttons and the navigation pane follow Windows 11's conventions, so the app reads as one look.
4. **When in doubt, File Explorer.** Spacing, row heights, the command bar, the navigation pane, InfoBars, menus, dialogs, typography, focus and hover follow native Windows 11 apps (File Explorer first, then Notepad, Settings, Photos, the new Outlook). The Mac and Linux apps say which elements a mail app shows; Windows 11 says how they look and behave.

## How it is built

- `app/res/app.manifest` depends on Common Controls 6.
- `app/src/look.h` and `look.cpp` are the one place for colors, edges and Windows 11 conventions:
    - a `Palette` of named roles (window, face, text, gray text, line, divider, selected, hot row, accent, note, the security bar's tones), Windows 11's light values with the user's accent (`lookrules.h`, checked by `app/tests/look_test.cpp`), the system's colors under high contrast;
    - `Frame(dc, rect, kind)` for edges: rounded tints, one-pixel lines, cards;
    - `look::Start` hooks the window thread (`WH_CBT`): windows of classes look gave a background erase in the role's color of the moment, client edges are drawn as one line, group boxes as semibold headings, etched lines as one line, status bars as plain gray words without dividers, and the windows that hold toolbars draw their buttons' hover and pressed states as rounded tints;
    - `DecorateWindow`: the title bar and the menu bar on the window's face, one surface with the command bar (the panes paint opaque with GDI, so Mica could only tint the title bar apart from the bar under it); small rounded corners on popups;
    - `ThemeTree` and `NavigationRow`/`NavigationMarker`: the folder tree as Explorer's navigation pane (full rows, no lines, a rounded selection with an accent bar, focus cues only after the keyboard is used); `ThemeList`: the list view's own theme (Explorer's draws a line down between the columns of every row), double buffered;
    - `FlatButton`, `PushButtonFace` (a split button drawn as one), `TrackHover`, `RoundEdge` (the search box), `CircleOff` (a sender's picture as a circle), `TabPaneBrush` (the controls on a tab strip's pane).
- The palette is rebuilt on `WM_SETTINGCHANGE` and `WM_SYSCOLORCHANGE`, and every window is drawn again.

## Part by part

- **Fonts:** the message font, Segoe UI at 9 points, as Windows 11's Win32 windows (Explorer's tree and lists, its dialogs) use it; `core::WindowsFont()` still wins for the languages that need their own face. Segoe UI Variable was tried and dropped: GDI measures it differently from how the controls draw it.
- **Command bar:** one slim row, 20 pixel Fluent icons, labels beside the main actions (Create Mail, Reply, Reply All, Forward, Delete, Archive, Junk, Send/Recv) and icon-only buttons with tooltips for the rest, rounded hover and pressed tints, split buttons with their arrow; a rounded search box at the right.
- **Folder tree:** Explorer's navigation pane. No folder bar over the panes and no Folders caption: the title bar names the folder, the toolbar's Folders button turns the tree on and off, View > Go to Folder chooses a folder while it is hidden.
- **Message list:** 24 pixel rows (Explorer's compact density), no column stripes, the selection a tint of the accent without a dotted rectangle, a quiet chevron before a conversation's subject, the header's own sort arrows.
- **Reading pane:** a message alone has its header on the window's color with a line under it; a conversation's messages are cards with a one-pixel line and 4 pixel corners, the selected one's line in the accent. Sender pictures are circles. Reply, Reply All, Forward and More are flat icon buttons with tooltips.
- **Information bars:** Windows 11's InfoBar: the notes' tint, the information icon, the words, a themed split button.
- **Status bar:** plain gray words, no dividers, no size grip, nothing when idle.
- **Options:** the groups are semibold headings over their controls on the tab pane's color.
- **Separators** are one-pixel lines; links use the accent and are underlined only under the mouse; Back and Next say so without arrows.
- **Icons:** `scripts/build-icons.sh` makes 32-bit PNG strips with alpha, loaded into `ILC_COLOR32` image lists. In dark mode `ui.cpp` turns each strip's ink into its dark one as it loads it (Fluent's light glyph color, the security bar's dark tones, gray text for the quiet marks), into the same image lists, so no second set of strips is kept.

## Dark mode (step 3)

Built as planned, with these choices: no setting of the app's own (it follows Windows' app mode, read from `AppsUseLightTheme`, live on `WM_SETTINGCHANGE`); Options' "Show messages on a dark background" now shows on Windows too; the dark window color is the documents' dark background (`#1E1F22`, pe-html `dark.rs`), so a body and its card are one surface; text fields are a step over the face (the `Field` role, WinUI's dark text box); a list's dark theme draws lines between its columns, which look paints over before the rows are drawn (`CoverColumnLines`), as File Explorer's lists have none; message boxes and the system's file dialogs are left as Windows draws them.

The documented parts are the title bar (DWM) and the web views. Everything else needs uxtheme's unnamed exports, loaded by ordinal with `GetProcAddress`, and is turned on only on known Windows 10 1809+ and Windows 11 builds:

- `SetPreferredAppMode(AllowDark)` (ordinal 135) at start, `AllowDarkModeForWindow` (133) on each top-level window, and `RefreshImmersiveColorPolicyState` (104) and `FlushMenuThemes` (136) when the mode changes. This gives dark popup menus, context menus and scroll bars.
- `SetWindowTheme(L"DarkMode_Explorer")` on the tree, buttons, list boxes, tooltips, toolbars and scroll bars; `L"DarkMode_ItemsView"` on the list views and their headers, plus header custom draw for its text color; `L"DarkMode_CFD"` on edit fields and combo boxes. Controls made while dark take their theme as they are made (look's hook), and every window of the thread again when the mode changes.
- **The menu bar** is drawn through the undocumented `WM_UAHDRAWMENU` and `WM_UAHDRAWMENUITEM` messages (0x91 and 0x92), as Notepad++ does, in `look.cpp`.
- **Check boxes and radio buttons** are drawn by look in dark (the theme's dark box or circle, their words in the face's color: a themed button ignores `WM_CTLCOLORBTN`'s); group boxes and the status bar are already drawn by look. The windows of the app's own classes give their controls dark colors (`WM_CTLCOLOR*`) where they leave them to Windows.
- **Tabs in Options** are drawn by the app in dark.
- **Web views:** `dark_messages` shows on Windows too (`core/settings.toml`), and Windows calls `pe_follow_dark_windows` at start as the Mac does, so the documents carry both looks while it is on. `webview::FollowLook` sets the WebView2 profile's `PreferredColorScheme` to the mode and each controller's `DefaultBackgroundColor` to the window's color, again when the mode changes, so the documents change look without being made again and no white flash shows. The help's Windows style has a dark look of its own. The Print window keeps light.
- All of this lives in `look.cpp` behind `Dark()`. No other file knows about ordinals. If any ordinal is missing, the app stays light and logs why.

## Order of work (pull requests)

1. **The palette.** `look.h` and `look.cpp`, every `GetSysColor`, `GetSysColorBrush` and `DrawEdge` call of the self-drawn code moved onto it (#294).
2. **Windows 11 light.** Common Controls 6 in the manifest, look's hooks, the command bar, the navigation pane, the list, the reading pane, the information bars, the status bar, Options, the alpha icon strips; the Outlook Express look's folder bar, Folders caption, 3D edges and classic stack removed.
3. **Dark mode.** The uxtheme layer, the menu bar, check boxes, tabs, the web views (`dark_messages` on Windows).
4. **Homepage.** The Windows screenshots and words.

Each PR carries its own tests, help and translations, and the Fider post is updated at each step.

## Tests

- `scripts/ui-e2e.ps1` runs the whole scenario; its checks of words that fit their controls measure in the app itself (`kTestFits`), which has the font the words were drawn in.
- A dark pass (step 3) switches the user's app mode in the registry (`AppsUseLightTheme` = 0) with `reg.exe`, takes the same screenshots, and sets it back.
- Unit tests where there is logic: the palette's roles (`app/tests/look_test.cpp`, run by `scripts/win-build.cmd`).
- Review each screenshot as the UX review loop does, at 100 and 150 percent, light and dark, and in high contrast once.

## Risks

- **Undocumented uxtheme ordinals** could change in a Windows update. Everything stays behind a build check and a fallback to light. The same calls are used by Notepad++, Explorer++ and many others, so a break would be widely noticed and quickly worked around.
- **ESET on the build machine** has deleted the UI test's `Add-Type` helpers before. The dark pass changes the registry with `reg.exe`, not new PowerShell types.

## Not in this plan

- **Per-monitor DPI.** Today `Scale()` uses one DPI for the whole process (`dpiAware=true`, system DPI), so windows blur on a second screen with different scaling. It is its own change: every `Scale()` call needs the window's DPI.
- **Mica behind the client area.** The panes paint opaque with GDI. Making them transparent would mean moving their painting to Direct2D or DirectComposition.
- **WinUI 3.** It was considered and not chosen: a rewrite, and DLLs next to the exe.
