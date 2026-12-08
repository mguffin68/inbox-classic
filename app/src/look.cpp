// The palette of the self-drawn parts (look.h): Windows 11's light or dark colors with the user's accent (the system's
// under high contrast), one-pixel lines and rounded corners, and the conventions of Windows 11's windows and controls.
// Dark mode: the documented title bar (DWM), and for the rest uxtheme's unnamed exports, loaded by ordinal and used only
// on Windows builds known to have them, as File Explorer, Notepad++ and others do; no other file knows of them.

#include "look.h"

#include <array>
#include <algorithm>
#include <string>
#include <unordered_map>
#include <string_view>
#include <vector>

#include <dwmapi.h>
#include <uxtheme.h>
#include <vssym32.h>
#include <windowsx.h>

#include "app.h"

namespace look {

namespace {

constexpr size_t kRoles = static_cast<size_t>(Role::Count);
// a role mixed from others (or a color of its own) rather than one system color
constexpr int kMixed = -1;

// the system color of each role under high contrast, in the order of Role
constexpr std::array<int, kRoles> kSystem = {
    COLOR_WINDOW,        COLOR_WINDOW,     COLOR_WINDOWTEXT, COLOR_BTNFACE, COLOR_BTNTEXT,  COLOR_GRAYTEXT, COLOR_BTNSHADOW,
    COLOR_BTNFACE,       COLOR_HIGHLIGHT,  COLOR_HIGHLIGHTTEXT, COLOR_BTNFACE, COLOR_BTNTEXT, kMixed,
    COLOR_HOTLIGHT,      COLOR_WINDOW,     COLOR_INFOBK,  COLOR_INFOTEXT, COLOR_INFOTEXT, COLOR_MENU,
    COLOR_BTNTEXT,       COLOR_BTNFACE,
    // the security bar's tones: colors of their own
    kMixed, kMixed, kMixed, kMixed, kMixed, kMixed, kMixed, kMixed, kMixed, kMixed, kMixed, kMixed,
    // the inspector's kinds and Wire's tokens: the window's text under high contrast
    COLOR_WINDOWTEXT, COLOR_WINDOWTEXT, COLOR_WINDOWTEXT, COLOR_WINDOWTEXT, COLOR_WINDOWTEXT, COLOR_WINDOWTEXT,
    COLOR_WINDOWTEXT, COLOR_WINDOWTEXT,
};

using Colors = std::array<COLORREF, kRoles>;

struct Palette {
    Colors colors = {};
    std::array<HBRUSH, kRoles> brushes = {};
    // the brushes made here, deleted when the palette is built again; the system's own (the window's, the face's) are
    // not
    std::array<bool, kRoles> owned = {};
};

Palette g_palette;
bool g_built = false;
// whether the palette is dark (Dark())
bool g_dark = false;
// OnChange's listeners
std::vector<void (*)()> g_listeners;
// the brush of a tab strip's pane (TabPaneBrush), made again after the colors change
HBRUSH g_paneBrush = nullptr;

size_t Index(Role role) {
    return static_cast<size_t>(role);
}

// the security bar's tones, those of the labels of a message's parts (pe-html secure.rs, light or dark), each frame
// faded toward its fill as Windows 11's info bars have it
void ToneColors(Colors& colors, bool dark = false) {
    using Tones = std::array<std::pair<Role, COLORREF>, 12>;
    static const Tones light = {{
        {Role::VerifiedFrame, RGB(0x2e, 0x7d, 0x32)}, {Role::VerifiedFill, RGB(0xe8, 0xf5, 0xe9)}, {Role::VerifiedText, RGB(0x1b, 0x5e, 0x20)},
        {Role::GoodFrame, RGB(0x1f, 0x5f, 0xae)},     {Role::GoodFill, RGB(0xe6, 0xee, 0xfa)},     {Role::GoodText, RGB(0x17, 0x4a, 0x87)},
        {Role::WarningFrame, RGB(0xb2, 0x6a, 0x00)},  {Role::WarningFill, RGB(0xff, 0xf4, 0xe0)},  {Role::WarningText, RGB(0x7a, 0x48, 0x00)},
        {Role::NeutralFrame, RGB(0x9e, 0x9e, 0x9e)},  {Role::NeutralFill, RGB(0xf2, 0xf2, 0xf2)},  {Role::NeutralText, RGB(0x44, 0x44, 0x44)},
    }};
    static const Tones night = {{
        {Role::VerifiedFrame, RGB(0x66, 0xbb, 0x6a)}, {Role::VerifiedFill, RGB(0x1b, 0x33, 0x20)}, {Role::VerifiedText, RGB(0xa5, 0xd6, 0xa7)},
        {Role::GoodFrame, RGB(0x7f, 0xb0, 0xf0)},     {Role::GoodFill, RGB(0x1f, 0x2c, 0x40)},     {Role::GoodText, RGB(0xbc, 0xd6, 0xf7)},
        {Role::WarningFrame, RGB(0xf0, 0xb4, 0x5a)},  {Role::WarningFill, RGB(0x3a, 0x2c, 0x14)},  {Role::WarningText, RGB(0xf6, 0xd2, 0x9c)},
        {Role::NeutralFrame, RGB(0x77, 0x77, 0x77)},  {Role::NeutralFill, RGB(0x2a, 0x2a, 0x2a)},  {Role::NeutralText, RGB(0xcc, 0xcc, 0xcc)},
    }};
    for (auto [role, color] : dark ? night : light) {
        colors[Index(role)] = color;
    }
    for (auto [frame, fill] : {std::pair{Role::VerifiedFrame, Role::VerifiedFill}, std::pair{Role::GoodFrame, Role::GoodFill},
                               std::pair{Role::WarningFrame, Role::WarningFill}, std::pair{Role::NeutralFrame, Role::NeutralFill}}) {
        colors[Index(frame)] = Mix(colors[Index(frame)], colors[Index(fill)], 128);
    }
}

// the Message Inspector's colours of the kinds of parts and of Wire's tokens (lookrules.h), light or dark
void KindColors(Colors& colors, bool dark) {
    const auto& palette = dark ? kinds::kDark : kinds::kLight;
    for (size_t i = 0; i < palette.size(); ++i) {
        colors[Index(Role::KindText) + i] = palette[i];
    }
}

bool HighContrast() {
    HIGHCONTRASTW contrast = {sizeof(contrast)};
    return SystemParametersInfoW(SPI_GETHIGHCONTRAST, sizeof(contrast), &contrast, 0) && (contrast.dwFlags & HCF_HIGHCONTRASTON);
}

// high contrast: the system's colors, the row under the mouse halfway from the window to the face
Colors SystemColors() {
    Colors colors = {};
    for (size_t i = 0; i < kRoles; ++i) {
        colors[i] = kSystem[i] == kMixed ? 0 : GetSysColor(kSystem[i]);
    }
    colors[Index(Role::HotRow)] = MixColors(colors[Index(Role::Window)], colors[Index(Role::Face)], 128);
    ToneColors(colors);
    return colors;
}

// the user's accent with its darker and lighter steps (Settings > Personalization > Colors), Windows' blue when it
// names none
struct AccentSteps {
    COLORREF accent, darker, lighter;
};

AccentSteps Accent() {
    BYTE palette[32] = {};
    DWORD size = sizeof(palette);
    if (RegGetValueW(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent", L"AccentPalette",
                     RRF_RT_REG_BINARY, nullptr, palette, &size) != ERROR_SUCCESS ||
        size < sizeof(palette)) {
        return {light::kAccent, light::kAccentDark, dark::kAccentLight};
    }
    // eight colors, light to dark, as R, G, B and a byte unused: the accent is the fourth, its darker step the fifth,
    // the second its lighter step that dark apps draw links in
    auto at = [&](int i) { return RGB(palette[i * 4], palette[i * 4 + 1], palette[i * 4 + 2]); };
    return {at(3), at(4), at(1)};
}

// Windows 11's light colors (lookrules.h) with the user's accent
Colors LightColors() {
    Colors colors = {};
    ToneColors(colors);
    KindColors(colors, false);
    auto [accent, accentDark, accentLight] = Accent();
    auto set = [&](Role role, COLORREF color) { colors[Index(role)] = color; };
    set(Role::Window, GetSysColor(COLOR_WINDOW));
    set(Role::Field, GetSysColor(COLOR_WINDOW));
    set(Role::Well, GetSysColor(COLOR_WINDOW));
    set(Role::Face, GetSysColor(COLOR_BTNFACE));
    for (Role role : {Role::Text, Role::FaceText, Role::SelectedText, Role::SelectedIdleText, Role::NoteText}) {
        set(role, light::kText);
    }
    set(Role::GrayText, light::kGrayText);
    // read on a note's tint too: 5.7 to 1 on Windows' blue (look_test)
    set(Role::NoteGrayText, light::kGrayText);
    set(Role::Line, light::kLine);
    set(Role::Divider, light::kDivider);
    set(Role::Selected, SelectionTint(accent));
    set(Role::SelectedIdle, light::kSelectedIdle);
    set(Role::HotRow, light::kHotRow);
    set(Role::Accent, LinkColor(accentDark));
    set(Role::Note, NoteTint(accent));
    set(Role::Menu, light::kMenu);
    set(Role::ErrorText, kErrorLight);
    set(Role::Initials, GetSysColor(COLOR_BTNFACE));
    return colors;
}

// Windows 11's dark colors (lookrules.h) with the user's accent
Colors DarkColors() {
    Colors colors = {};
    ToneColors(colors, true);
    KindColors(colors, true);
    auto [accent, accentDark, accentLight] = Accent();
    auto set = [&](Role role, COLORREF color) { colors[Index(role)] = color; };
    set(Role::Window, dark::kWindow);
    set(Role::Field, dark::kField);
    set(Role::Well, dark::kWindow);
    set(Role::Face, dark::kFace);
    for (Role role : {Role::Text, Role::FaceText, Role::SelectedText, Role::SelectedIdleText, Role::NoteText}) {
        set(role, dark::kText);
    }
    set(Role::GrayText, dark::kGrayText);
    set(Role::NoteGrayText, dark::kGrayText);
    set(Role::Line, dark::kLine);
    set(Role::Divider, dark::kDivider);
    set(Role::Selected, DarkSelectionTint(accent));
    set(Role::SelectedIdle, dark::kSelectedIdle);
    set(Role::HotRow, dark::kHotRow);
    set(Role::Accent, DarkLinkColor(accentLight));
    set(Role::Note, DarkNoteTint(accent));
    set(Role::Menu, dark::kMenu);
    set(Role::ErrorText, kErrorDark);
    set(Role::Initials, dark::kInitials);
    return colors;
}

void Build(const Colors& colors, bool dark) {
    if (g_paneBrush) {
        DeleteObject(g_paneBrush);
        g_paneBrush = nullptr;
    }
    for (size_t i = 0; i < kRoles; ++i) {
        if (g_palette.owned[i]) {
            DeleteObject(g_palette.brushes[i]);
        }
        // light: the window's and the face's brushes are the system's (their colors are); dark: all made here
        int system = dark ? kMixed : i == Index(Role::Window) ? COLOR_WINDOW : i == Index(Role::Face) ? COLOR_BTNFACE : kMixed;
        g_palette.colors[i] = colors[i];
        g_palette.owned[i] = system == kMixed;
        g_palette.brushes[i] = g_palette.owned[i] ? CreateSolidBrush(colors[i]) : GetSysColorBrush(system);
    }
    g_built = true;
    g_dark = dark;
}

// ---- dark mode: uxtheme's unnamed exports ----

// SetPreferredAppMode (135): 1 lets the app's menus and scroll bars be dark when Windows' app mode is
using SetPreferredAppModeFn = int(WINAPI*)(int mode);
// AllowDarkModeForWindow (133): a window's dark themes (its scroll bars, its controls' DarkMode_ classes) allowed
using AllowDarkModeForWindowFn = BOOL(WINAPI*)(HWND window, BOOL allow);
// RefreshImmersiveColorPolicyState (104) and FlushMenuThemes (136): the app mode read again, menus drawn in it
using RefreshFn = void(WINAPI*)();

struct DarkApi {
    SetPreferredAppModeFn setPreferredAppMode = nullptr;
    AllowDarkModeForWindowFn allowForWindow = nullptr;
    RefreshFn refreshPolicy = nullptr;
    RefreshFn flushMenuThemes = nullptr;
    bool loaded = false;
};
DarkApi g_api;
// Options' appearance (SetAppearance)
PeAppearance g_appearance = PE_APPEARANCE_SYSTEM;

// uxtheme's app mode for the appearance: 1 dark menus and scroll bars when Windows' app mode is dark, 2 always dark, 3
// always light
int PreferredAppMode() {
    constexpr int kAllowDark = 1, kForceDark = 2, kForceLight = 3;
    switch (g_appearance) {
    case PE_APPEARANCE_LIGHT:
        return kForceLight;
    case PE_APPEARANCE_DARK:
        return kForceDark;
    case PE_APPEARANCE_SYSTEM:
        break;
    }
    return kAllowDark;
}

// Windows' build number (10.0.x for Windows 10 and 11), 0 when it can not be read
DWORD WindowsBuild() {
    using GetVersionFn = void(WINAPI*)(DWORD*, DWORD*, DWORD*);
    auto get = reinterpret_cast<GetVersionFn>(GetProcAddress(GetModuleHandleW(L"ntdll.dll"), "RtlGetNtVersionNumbers"));
    DWORD major = 0, minor = 0, build = 0;
    if (get) {
        get(&major, &minor, &build);
    }
    return major == 10 ? (build & ~0xF0000000) : 0;
}

// the exports loaded on Windows 10 1809 (build 17763) and newer, where they all are; anything else stays light and the
// reason goes to the debugger's output
void LoadDarkApi() {
    constexpr DWORD kFirstBuild = 17763;
    if (WindowsBuild() < kFirstBuild) {
        OutputDebugStringW(L"Inbox Classic: dark mode needs Windows 10 1809 or newer, staying light\n");
        return;
    }
    HMODULE uxtheme = LoadLibraryExW(L"uxtheme.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
    if (!uxtheme) {
        OutputDebugStringW(L"Inbox Classic: uxtheme.dll not loaded, staying light\n");
        return;
    }
    auto ordinal = [uxtheme](WORD number) { return GetProcAddress(uxtheme, MAKEINTRESOURCEA(number)); };
    g_api.setPreferredAppMode = reinterpret_cast<SetPreferredAppModeFn>(ordinal(135));
    g_api.allowForWindow = reinterpret_cast<AllowDarkModeForWindowFn>(ordinal(133));
    g_api.refreshPolicy = reinterpret_cast<RefreshFn>(ordinal(104));
    g_api.flushMenuThemes = reinterpret_cast<RefreshFn>(ordinal(136));
    g_api.loaded = g_api.setPreferredAppMode && g_api.allowForWindow && g_api.refreshPolicy && g_api.flushMenuThemes;
    if (!g_api.loaded) {
        OutputDebugStringW(L"Inbox Classic: uxtheme's dark mode exports are missing, staying light\n");
        return;
    }
    g_api.setPreferredAppMode(PreferredAppMode());
    g_api.refreshPolicy();
    g_api.flushMenuThemes();
}

// Windows' app mode (Settings > Personalization > Colors > Choose your app mode) is dark
bool AppModeDark() {
    DWORD light = 1, size = sizeof(light);
    return RegGetValueW(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize", L"AppsUseLightTheme",
                        RRF_RT_REG_DWORD, nullptr, &light, &size) == ERROR_SUCCESS &&
           light == 0;
}

// the colors of the moment, and whether they are dark
Colors CurrentColors(bool& dark) {
    dark = false;
    if (HighContrast()) {
        return SystemColors();
    }
    dark = g_api.loaded && pe_appearance_dark(g_appearance, g_appearance == PE_APPEARANCE_SYSTEM && AppModeDark());
    return dark ? DarkColors() : LightColors();
}

const Palette& Get() {
    if (!g_built) {
        bool dark = false;
        Colors colors = CurrentColors(dark);
        Build(colors, dark);
    }
    return g_palette;
}


// ---- the window thread's hook ----

// the brush each role's class background was registered with (never deleted: a class keeps it)
std::array<HBRUSH, kRoles> g_backgrounds = {};
HHOOK g_createHook = nullptr;

// a window of a class look gave its background erases it in its role's color of the moment, so the colors can change
// while it lives (Refresh) without the class's brush changing
LRESULT CALLBACK EraseProc(HWND hwnd, UINT message, WPARAM wParam, LPARAM lParam, UINT_PTR, DWORD_PTR role) {
    if (message == WM_ERASEBKGND) {
        RECT area;
        GetClientRect(hwnd, &area);
        FillRect(reinterpret_cast<HDC>(wParam), &area, Brush(static_cast<Role>(role)));
        return 1;
    }
    if (message == WM_NCDESTROY) {
        RemoveWindowSubclass(hwnd, EraseProc, 0);
    }
    return DefSubclassProc(hwnd, message, wParam, lParam);
}

// a window's client edge (WS_EX_CLIENTEDGE) drawn as one line in the color of lines, not sunk in 3D: the window
// draws its frame and scroll bars, then the edge's two pixels are drawn again over it, the line and the window's color
// inside it
// the property of a window whose flat edge has round corners (RoundEdge)
const wchar_t* const kRound = L"InboxClassicRound";
// the property of a window DecorateWindow decorated: its kind, plus one, for Refresh to decorate it again
const wchar_t* const kDecorated = L"InboxClassicKind";

LRESULT CALLBACK FlatEdgeProc(HWND hwnd, UINT message, WPARAM wParam, LPARAM lParam, UINT_PTR, DWORD_PTR) {
    LRESULT result = DefSubclassProc(hwnd, message, wParam, lParam);
    bool round = GetPropW(hwnd, kRound) != nullptr;
    int radius = Scale(8);
    if (message == WM_NCPAINT) {
        HDC dc = GetWindowDC(hwnd);
        RECT box;
        GetWindowRect(hwnd, &box);
        OffsetRect(&box, -box.left, -box.top);
        if (round) {
            // the line, and the window's color inside it, as rounded rectangles (the window's region cuts the corners)
            HGDIOBJ brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
            HGDIOBJ pen = SelectObject(dc, GetStockObject(DC_PEN));
            SetDCPenColor(dc, Color(Role::Line));
            RoundRect(dc, box.left, box.top, box.right, box.bottom, radius, radius);
            SetDCPenColor(dc, Color(Role::Field));
            RoundRect(dc, box.left + 1, box.top + 1, box.right - 1, box.bottom - 1, radius - 2, radius - 2);
            SelectObject(dc, pen);
            SelectObject(dc, brush);
        } else {
            SetDCBrushColor(dc, Color(Role::Line));
            FrameRect(dc, &box, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
            InflateRect(&box, -1, -1);
            SetDCBrushColor(dc, Color(Role::Window));
            FrameRect(dc, &box, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
        }
        ReleaseDC(hwnd, dc);
    } else if (message == WM_WINDOWPOSCHANGED && round) {
        RECT box;
        GetWindowRect(hwnd, &box);
        SetWindowRgn(hwnd, CreateRoundRectRgn(0, 0, box.right - box.left + 1, box.bottom - box.top + 1, radius, radius), TRUE);
    } else if (message == WM_NCDESTROY) {
        RemovePropW(hwnd, kRound);
        RemoveWindowSubclass(hwnd, FlatEdgeProc, 0);
    }
    return result;
}

// the text of a window
std::wstring TextOf(HWND window) {
    std::wstring text(static_cast<size_t>(GetWindowTextLengthW(window)) + 1, L'\0');
    text.resize(static_cast<size_t>(GetWindowTextW(window, text.data(), static_cast<int>(text.size()))));
    return text;
}

// the semibold of a font, made once for each
HFONT SemiboldOf(HFONT font) {
    static std::unordered_map<HFONT, HFONT> made;
    HFONT& semibold = made[font];
    if (!semibold) {
        LOGFONTW face = {};
        GetObjectW(font ? font : static_cast<HFONT>(GetStockObject(DEFAULT_GUI_FONT)), sizeof(face), &face);
        face.lfWeight = FW_SEMIBOLD;
        semibold = CreateFontIndirectW(&face);
    }
    return semibold;
}

// what a control lies on, as its window paints it (WM_CTLCOLORSTATIC: the face, a tab strip's pane)
HBRUSH BackgroundOf(HWND control, HDC dc) {
    auto brush = reinterpret_cast<HBRUSH>(SendMessageW(GetParent(control), WM_CTLCOLORSTATIC, reinterpret_cast<WPARAM>(dc),
                                                       reinterpret_cast<LPARAM>(control)));
    return brush ? brush : Brush(Role::Face);
}

// the font of a group box's heading
HFONT HeadingFont(HWND hwnd) {
    return SemiboldOf(reinterpret_cast<HFONT>(SendMessageW(hwnd, WM_GETFONT, 0, 0)));
}

// the band of a group box its heading takes, at its top, measured in `dc` with the heading's font selected: the rest
// of the box is where its controls lie
RECT HeadingBand(HWND hwnd, HDC dc) {
    RECT band;
    GetClientRect(hwnd, &band);
    TEXTMETRICW metrics = {};
    GetTextMetricsW(dc, &metrics);
    band.bottom = std::min(band.bottom, band.top + metrics.tmHeight);
    return band;
}

// the controls a group box lies over left out of what it paints in `dc`: made after it, they are under it in the Z
// order, so painting all of it would paint over them whenever the box draws again. A sibling under the whole box (the
// tab strip whose pane it lies on) is not one of them
void ExcludeItsControls(HWND hwnd, HDC dc) {
    RECT box;
    GetWindowRect(hwnd, &box);
    for (HWND sibling = GetWindow(GetParent(hwnd), GW_CHILD); sibling; sibling = GetWindow(sibling, GW_HWNDNEXT)) {
        RECT place, both;
        if (sibling == hwnd || !IsWindowVisible(sibling) || !GetWindowRect(sibling, &place) || !IntersectRect(&both, &place, &box) ||
            EqualRect(&both, &box)) {
            continue;
        }
        MapWindowPoints(nullptr, hwnd, reinterpret_cast<POINT*>(&both), 2);
        ExcludeClipRect(dc, both.left, both.top, both.right, both.bottom);
    }
}

// a group box: no frame, its title a semibold heading over the controls, as Windows 11's settings have it. It paints
// what it lies on between its controls (the tab strip under it leaves the box out of its own painting), never over them
LRESULT CALLBACK GroupProc(HWND hwnd, UINT message, WPARAM wParam, LPARAM lParam, UINT_PTR, DWORD_PTR) {
    switch (message) {
    case WM_PAINT: {
        PAINTSTRUCT paint;
        HDC dc = BeginPaint(hwnd, &paint);
        HGDIOBJ old = SelectObject(dc, HeadingFont(hwnd));
        RECT band = HeadingBand(hwnd, dc);
        // what the window it lies on paints its controls on (the pane of a tab strip, a dialog's face)
        RECT area;
        GetClientRect(hwnd, &area);
        int saved = SaveDC(dc);
        ExcludeItsControls(hwnd, dc);
        FillRect(dc, &area, BackgroundOf(hwnd, dc));
        RestoreDC(dc, saved);
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, Color(IsWindowEnabled(hwnd) ? Role::FaceText : Role::GrayText));
        std::wstring text = TextOf(hwnd);
        DrawTextW(dc, text.c_str(), static_cast<int>(text.size()), &band, DT_LEFT | DT_TOP | DT_SINGLELINE | DT_HIDEPREFIX);
        SelectObject(dc, old);
        EndPaint(hwnd, &paint);
        return 0;
    }
    case WM_ERASEBKGND:
        // WM_PAINT fills it, around its controls
        return 1;
    case WM_SETTEXT:
    case WM_ENABLE: {
        // the button would draw its frame at once, over the box: the words kept as any window keeps them, and only
        // the heading drawn again
        LRESULT result = message == WM_SETTEXT ? DefWindowProcW(hwnd, message, wParam, lParam) : 0;
        HDC dc = GetDC(hwnd);
        HGDIOBJ old = SelectObject(dc, HeadingFont(hwnd));
        RECT band = HeadingBand(hwnd, dc);
        SelectObject(dc, old);
        ReleaseDC(hwnd, dc);
        InvalidateRect(hwnd, &band, FALSE);
        return result;
    }
    case WM_NCDESTROY:
        RemoveWindowSubclass(hwnd, GroupProc, 0);
        break;
    }
    return DefSubclassProc(hwnd, message, wParam, lParam);
}

// a status bar: plain gray words on the face, spaced as its parts are, without the borders and dividers of
// Windows 10 and before, as Windows 11's own status bars
void PaintStatus(HWND hwnd) {
    PAINTSTRUCT paint;
    HDC dc = BeginPaint(hwnd, &paint);
    RECT client;
    GetClientRect(hwnd, &client);
    FillRect(dc, &client, Brush(Role::Face));
    HGDIOBJ old = SelectObject(dc, reinterpret_cast<HFONT>(SendMessageW(hwnd, WM_GETFONT, 0, 0)));
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, Color(Role::GrayText));
    // the parts' words from the left, each where the one before it ends when that one says nothing, as Explorer's status
    // text; the last part (the counts) at its own place
    int parts = static_cast<int>(SendMessageW(hwnd, SB_GETPARTS, 0, 0));
    int free = -1;
    for (int i = 0; i < parts; i++) {
        RECT part = {};
        SendMessageW(hwnd, SB_GETRECT, i, reinterpret_cast<LPARAM>(&part));
        std::wstring text(LOWORD(SendMessageW(hwnd, SB_GETTEXTLENGTHW, i, 0)) + 1, L'\0');
        SendMessageW(hwnd, SB_GETTEXTW, i, reinterpret_cast<LPARAM>(text.data()));
        text.resize(wcslen(text.c_str()));
        if (text.empty()) {
            free = free < 0 ? part.left : free;
            continue;
        }
        if (free >= 0 && i + 1 < parts) {
            part.left = free;
        }
        free = -1;
        part.left += Scale(8);
        DrawTextW(dc, text.c_str(), static_cast<int>(text.size()), &part, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
    }
    SelectObject(dc, old);
    EndPaint(hwnd, &paint);
}

LRESULT CALLBACK StatusProc(HWND hwnd, UINT message, WPARAM wParam, LPARAM lParam, UINT_PTR, DWORD_PTR) {
    switch (message) {
    case WM_PAINT:
        PaintStatus(hwnd);
        return 0;
    case WM_ERASEBKGND:
        return 1;
    case SB_SETTEXTW: {
        // drawn again whole: a part's words may be shorter than before
        LRESULT result = DefSubclassProc(hwnd, message, wParam, lParam);
        InvalidateRect(hwnd, nullptr, FALSE);
        return result;
    }
    case WM_NCDESTROY:
        RemoveWindowSubclass(hwnd, StatusProc, 0);
        break;
    }
    return DefSubclassProc(hwnd, message, wParam, lParam);
}

void RoundFill(HDC dc, const RECT& rect, COLORREF color);
// the face tinted toward its words by `weight` (of 255): a button's or a tab's hover and pressed states, light or dark
COLORREF FaceTint(int weight) {
    return Mix(Color(Role::Face), Color(Role::Text), weight);
}

// an etched line (SS_ETCHEDHORZ): one pixel in the color of lines, on what it lies on. The static keeps its etch's
// shadow in a border of its own (a gray row above the line), so the whole window is drawn, border and all
void PaintRule(HWND hwnd) {
    HDC dc = GetWindowDC(hwnd);
    RECT area;
    GetWindowRect(hwnd, &area);
    OffsetRect(&area, -area.left, -area.top);
    FillRect(dc, &area, BackgroundOf(hwnd, dc));
    area.bottom = area.top + 1;
    SetDCBrushColor(dc, Color(Role::Line));
    FillRect(dc, &area, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
    ReleaseDC(hwnd, dc);
}

LRESULT CALLBACK RuleProc(HWND hwnd, UINT message, WPARAM wParam, LPARAM lParam, UINT_PTR, DWORD_PTR) {
    switch (message) {
    case WM_PAINT: {
        PAINTSTRUCT paint;
        BeginPaint(hwnd, &paint);
        EndPaint(hwnd, &paint);
        PaintRule(hwnd);
        return 0;
    }
    case WM_NCPAINT:
        PaintRule(hwnd);
        return 0;
    case WM_NCDESTROY:
        RemoveWindowSubclass(hwnd, RuleProc, 0);
        break;
    }
    return DefSubclassProc(hwnd, message, wParam, lParam);
}

// a split button's arrow in dark, in the face's words: the theme's own is drawn too dim to see there. The arrow's
// place painted in the color around it first (taken from its corner), then a chevron
void DropArrow(const NMTBCUSTOMDRAW* draw) {
    HWND bar = draw->nmcd.hdr.hwndFrom;
    TBBUTTONINFOW info = {sizeof(info), TBIF_STYLE};
    auto id = static_cast<WPARAM>(draw->nmcd.dwItemSpec);
    RECT drop;
    if (SendMessageW(bar, TB_GETBUTTONINFOW, id, reinterpret_cast<LPARAM>(&info)) < 0 ||
        !(info.fsStyle & (BTNS_DROPDOWN | BTNS_WHOLEDROPDOWN)) ||
        !SendMessageW(bar, TB_GETITEMDROPDOWNRECT, SendMessageW(bar, TB_COMMANDTOINDEX, id, 0), reinterpret_cast<LPARAM>(&drop))) {
        return;
    }
    HDC dc = draw->nmcd.hdc;
    int size = Scale(8), x = (drop.left + drop.right) / 2, y = (drop.top + drop.bottom) / 2;
    RECT place = {x - size / 2 - 1, y - size / 2, x + size / 2 + 2, y + size / 2 + 1};
    SetDCBrushColor(dc, GetPixel(dc, x, drop.top + Scale(3)));
    FillRect(dc, &place, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
    HPEN pen = CreatePen(PS_SOLID, std::max(1, Scale(1)), Color(Role::FaceText));
    HGDIOBJ old = SelectObject(dc, pen);
    int half = size / 2, rise = size / 4;
    POINT chevron[] = {{x - half, y - rise}, {x, y + rise}, {x + half + 1, y - rise - 1}};
    Polyline(dc, chevron, 3);
    SelectObject(dc, old);
    DeleteObject(pen);
}

// the window a toolbar lies on draws its buttons' hover and pressed states as Windows 11's command bars: a rounded tint
// of the text over the face, no 3D edge and no offset
LRESULT CALLBACK ToolbarHostProc(HWND hwnd, UINT message, WPARAM wParam, LPARAM lParam, UINT_PTR, DWORD_PTR) {
    if (message == WM_NCDESTROY) {
        RemoveWindowSubclass(hwnd, ToolbarHostProc, 0);
    }
    if (message != WM_NOTIFY || reinterpret_cast<NMHDR*>(lParam)->code != NM_CUSTOMDRAW) {
        return DefSubclassProc(hwnd, message, wParam, lParam);
    }
    auto* draw = reinterpret_cast<NMTBCUSTOMDRAW*>(lParam);
    wchar_t name[32] = L"";
    GetClassNameW(draw->nmcd.hdr.hwndFrom, name, static_cast<int>(std::size(name)));
    if (_wcsicmp(name, TOOLBARCLASSNAMEW) != 0) {
        return DefSubclassProc(hwnd, message, wParam, lParam);
    }
    if (draw->nmcd.dwDrawStage == CDDS_PREPAINT) {
        return CDRF_NOTIFYITEMDRAW;
    }
    if (draw->nmcd.dwDrawStage == CDDS_ITEMPOSTPAINT) {
        DropArrow(draw);
        return CDRF_DODEFAULT;
    }
    if (draw->nmcd.dwDrawStage != CDDS_ITEMPREPAINT) {
        return CDRF_DODEFAULT;
    }
    UINT state = draw->nmcd.uItemState;
    int weight = (state & CDIS_SELECTED) ? 30 : (state & CDIS_CHECKED) ? 22 : (state & CDIS_HOT) ? 14 : 0;
    if (weight && !(state & CDIS_DISABLED)) {
        RECT box = draw->nmcd.rc;
        InflateRect(&box, -1, -1);
        RoundFill(draw->nmcd.hdc, box, FaceTint(weight));
    }
    LRESULT flags = TBCDRF_NOBACKGROUND | TBCDRF_NOEDGES | TBCDRF_NOOFFSET | TBCDRF_NOETCHEDEFFECT;
    // the labels in the face's words, which the theme would draw black
    if (g_dark && !(state & CDIS_DISABLED)) {
        draw->clrText = draw->clrTextHighlight = Color(Role::FaceText);
        flags |= TBCDRF_USECDCOLORS | CDRF_NOTIFYPOSTPAINT;
    }
    return flags;
}

// ---- dark mode: the controls ----

// the messages Windows sends a window to draw its menu bar (uxtheme's, as Notepad++ and others draw it dark), and what
// they carry
constexpr UINT WM_UAHDRAWMENU = 0x0091;
constexpr UINT WM_UAHDRAWMENUITEM = 0x0092;
struct UahMenu {
    HMENU menu;
    HDC dc;
    DWORD flags;
};
union UahMenuItemMetrics {
    struct {
        DWORD cx, cy;
    } bar[2];
    struct {
        DWORD cx, cy;
    } popup[4];
};
struct UahMenuPopupMetrics {
    DWORD widths[4];
    DWORD update : 2;
};
struct UahMenuItem {
    int position;
    UahMenuItemMetrics metrics;
    UahMenuPopupMetrics popup;
};
struct UahDrawMenuItem {
    DRAWITEMSTRUCT item;
    UahMenu menu;
    UahMenuItem entry;
};

bool ClassIs(HWND window, const wchar_t* name) {
    wchar_t own[64] = L"";
    GetClassNameW(window, own, static_cast<int>(std::size(own)));
    return _wcsicmp(own, name) == 0;
}

// a window of the app's own classes (InboxClassicMain, the dialogs, the panes)
bool AppClass(const wchar_t* name) {
    return _wcsnicmp(name, L"InboxClassic", 12) == 0;
}

// whether a window is in one of Windows' own dialogs (a message box, a file dialog: class #32770), which keep the
// look Windows gives them
bool InSystemDialog(HWND window) {
    HWND root = window ? GetAncestor(window, GA_ROOT) : nullptr;
    return root && ClassIs(root, L"#32770");
}

void AllowDark(HWND window) {
    if (g_api.loaded) {
        g_api.allowForWindow(window, g_dark);
    }
}

// the title bar dark or light (DWMWA_USE_IMMERSIVE_DARK_MODE: 20, 19 before Windows 10 20H1)
void DarkTitle(HWND window) {
    BOOL on = g_dark;
    if (FAILED(DwmSetWindowAttribute(window, 20, &on, sizeof(on)))) {
        DwmSetWindowAttribute(window, 19, &on, sizeof(on));
    }
}

// a control's theme for the mode: Windows' dark classes of the themes (DarkMode_Explorer, DarkMode_CFD for fields,
// DarkMode_ItemsView for a list's header) and a list's and a tree's colors; their own light themes back in light
void ThemeControl(HWND window) {
    wchar_t name[64] = L"";
    GetClassNameW(window, name, static_cast<int>(std::size(name)));
    const wchar_t* explorer = g_dark ? L"DarkMode_Explorer" : nullptr;
    auto themeOf = [](HWND control, const wchar_t* className) {
        AllowDark(control);
        SetWindowTheme(control, className, nullptr);
    };
    auto theme = [&](const wchar_t* className) { themeOf(window, className); };
    if (_wcsicmp(name, WC_TREEVIEWW) == 0) {
        theme(g_dark ? explorer : L"Explorer");
        TreeView_SetBkColor(window, g_dark ? Color(Role::Window) : static_cast<COLORREF>(-1));
        TreeView_SetTextColor(window, g_dark ? Color(Role::Text) : static_cast<COLORREF>(-1));
    } else if (_wcsicmp(name, WC_LISTVIEWW) == 0) {
        theme(g_dark ? L"DarkMode_ItemsView" : nullptr);
        COLORREF back = g_dark ? Color(Role::Window) : GetSysColor(COLOR_WINDOW);
        ListView_SetBkColor(window, back);
        ListView_SetTextBkColor(window, back);
        ListView_SetTextColor(window, g_dark ? Color(Role::Text) : GetSysColor(COLOR_WINDOWTEXT));
        if (HWND header = ListView_GetHeader(window)) {
            themeOf(header, g_dark ? L"DarkMode_ItemsView" : nullptr);
        }
    } else if (_wcsicmp(name, WC_EDITW) == 0 || _wcsicmp(name, WC_COMBOBOXW) == 0) {
        theme(g_dark ? L"DarkMode_CFD" : nullptr);
        COMBOBOXINFO combo = {sizeof(combo)};
        if (_wcsicmp(name, WC_COMBOBOXW) == 0 && GetComboBoxInfo(window, &combo) && combo.hwndList) {
            themeOf(combo.hwndList, explorer);
        }
    } else if (_wcsicmp(name, WC_LISTBOXW) == 0 || _wcsicmp(name, L"ComboLBox") == 0 || _wcsicmp(name, WC_SCROLLBARW) == 0 ||
               _wcsicmp(name, TOOLTIPS_CLASSW) == 0 || _wcsicmp(name, WC_BUTTONW) == 0 || _wcsicmp(name, TOOLBARCLASSNAMEW) == 0) {
        theme(explorer);
    } else if (AppClass(name)) {
        AllowDark(window);
        if (GetWindowLongPtrW(window, GWL_STYLE) & (WS_VSCROLL | WS_HSCROLL)) {
            SetWindowTheme(window, explorer, nullptr);
        }
        if (!(GetWindowLongPtrW(window, GWL_STYLE) & WS_CHILD)) {
            DarkTitle(window);
        }
    }
}

// a window made while the app is dark takes its dark theme once it is made (WM_CREATE)
LRESULT CreatedDark(HWND hwnd, WPARAM wParam, LPARAM lParam) {
    LRESULT result = DefSubclassProc(hwnd, WM_CREATE, wParam, lParam);
    if (g_dark && result != -1) {
        ThemeControl(hwnd);
    }
    return result;
}

// a control made while the app is dark takes its dark theme once it is made; a list draws its header's words light
LRESULT CALLBACK ControlProc(HWND hwnd, UINT message, WPARAM wParam, LPARAM lParam, UINT_PTR, DWORD_PTR) {
    switch (message) {
    case WM_CREATE:
        return CreatedDark(hwnd, wParam, lParam);
    case WM_NOTIFY: {
        auto* header = reinterpret_cast<NMHDR*>(lParam);
        if (!g_dark || header->code != NM_CUSTOMDRAW || header->hwndFrom != ListView_GetHeader(hwnd)) {
            break;
        }
        auto* draw = reinterpret_cast<NMCUSTOMDRAW*>(lParam);
        if (draw->dwDrawStage == CDDS_PREPAINT) {
            return CDRF_NOTIFYITEMDRAW;
        }
        if (draw->dwDrawStage == CDDS_ITEMPREPAINT) {
            SetTextColor(draw->hdc, Color(Role::FaceText));
        }
        return CDRF_DODEFAULT;
    }
    case WM_NCDESTROY:
        RemoveWindowSubclass(hwnd, ControlProc, 0);
        break;
    }
    return DefSubclassProc(hwnd, message, wParam, lParam);
}


// whether a window shows its focus and its keys' letters (they are hidden until the keyboard is used)
bool ShowsCues(HWND window, UINT flag) {
    return !(SendMessageW(window, WM_QUERYUISTATE, 0, 0) & flag);
}

// a check box or radio button in dark: the theme's dark box or circle, its words in the face's color (a themed
// button draws them black whatever WM_CTLCOLORBTN says)
void PaintCheck(HWND hwnd, HDC dc) {
    RECT client;
    GetClientRect(hwnd, &client);
    FillRect(dc, &client, BackgroundOf(hwnd, dc));
    LONG_PTR style = GetWindowLongPtrW(hwnd, GWL_STYLE);
    LONG_PTR type = style & BS_TYPEMASK;
    bool radio = type == BS_RADIOBUTTON || type == BS_AUTORADIOBUTTON;
    auto state = static_cast<UINT>(SendMessageW(hwnd, BM_GETSTATE, 0, 0));
    bool disabled = !IsWindowEnabled(hwnd);
    int step = disabled ? 3 : (state & BST_PUSHED) ? 2 : (state & BST_HOT) ? 1 : 0;
    UINT check = state & (BST_CHECKED | BST_INDETERMINATE);
    int part = radio ? BP_RADIOBUTTON : BP_CHECKBOX;
    int base = radio ? (check ? RBS_CHECKEDNORMAL : RBS_UNCHECKEDNORMAL)
                     : (check & BST_INDETERMINATE) ? CBS_MIXEDNORMAL : check ? CBS_CHECKEDNORMAL : CBS_UNCHECKEDNORMAL;
    SIZE glyph = {Scale(13), Scale(13)};
    HTHEME theme = OpenThemeData(hwnd, L"Button");
    if (theme) {
        GetThemePartSize(theme, dc, part, base + step, nullptr, TS_DRAW, &glyph);
    }
    HGDIOBJ old = SelectObject(dc, reinterpret_cast<HFONT>(SendMessageW(hwnd, WM_GETFONT, 0, 0)));
    std::wstring text = TextOf(hwnd);
    UINT flags = DT_LEFT | (ShowsCues(hwnd, UISF_HIDEACCEL) ? 0 : DT_HIDEPREFIX);
    flags |= (style & BS_MULTILINE) ? DT_WORDBREAK : DT_SINGLELINE;
    RECT words = {client.left + glyph.cx + Scale(4), client.top, client.right, client.bottom};
    RECT measured = words;
    DrawTextW(dc, text.c_str(), static_cast<int>(text.size()), &measured, flags | DT_CALCRECT);
    int height = measured.bottom - measured.top;
    // the box beside the first line, both in the middle of the control (or at its top, BS_TOP)
    int top = (style & BS_TOP) ? client.top : (client.top + client.bottom - std::max<int>(height, glyph.cy)) / 2;
    int lineHeight = std::min<int>(height, (style & BS_MULTILINE) ? static_cast<int>(glyph.cy) : height);
    RECT box = {client.left, top + (std::max<int>(lineHeight, glyph.cy) - glyph.cy) / 2, client.left + glyph.cx, 0};
    box.bottom = box.top + glyph.cy;
    if (theme) {
        DrawThemeBackground(theme, dc, part, base + step, &box, nullptr);
        CloseThemeData(theme);
    } else {
        DrawFrameControl(dc, &box, DFC_BUTTON, (radio ? DFCS_BUTTONRADIO : DFCS_BUTTONCHECK) | (check ? DFCS_CHECKED : 0));
    }
    words.top = top + std::max<int>(0, (std::max<int>(height, glyph.cy) - height) / 2);
    words.bottom = words.top + height;
    words.right = std::min(client.right, words.left + (measured.right - measured.left));
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, Color(disabled ? Role::GrayText : Role::FaceText));
    DrawTextW(dc, text.c_str(), static_cast<int>(text.size()), &words, flags);
    if (GetFocus() == hwnd && ShowsCues(hwnd, UISF_HIDEFOCUS) && !text.empty()) {
        RECT focus = words;
        InflateRect(&focus, 1, 1);
        SetTextColor(dc, Color(Role::FaceText));
        DrawFocusRect(dc, &focus);
    }
    SelectObject(dc, old);
}

// paints through a buffer: `paint` draws on it
template <typename Paint>
void Buffered(HWND hwnd, HDC given, Paint paint) {
    PAINTSTRUCT ps = {};
    HDC dc = given ? given : BeginPaint(hwnd, &ps);
    RECT client;
    GetClientRect(hwnd, &client);
    HDC memory = nullptr;
    HPAINTBUFFER buffer = BeginBufferedPaint(dc, &client, BPBF_COMPATIBLEBITMAP, nullptr, &memory);
    paint(buffer ? memory : dc);
    if (buffer) {
        EndBufferedPaint(buffer, TRUE);
    }
    if (!given) {
        EndPaint(hwnd, &ps);
    }
}

LRESULT CALLBACK CheckProc(HWND hwnd, UINT message, WPARAM wParam, LPARAM lParam, UINT_PTR, DWORD_PTR) {
    if (message == WM_NCDESTROY) {
        RemoveWindowSubclass(hwnd, CheckProc, 0);
        return DefSubclassProc(hwnd, message, wParam, lParam);
    }
    if (!g_dark) {
        return DefSubclassProc(hwnd, message, wParam, lParam);
    }
    switch (message) {
    case WM_PAINT:
    case WM_PRINTCLIENT:
        Buffered(hwnd, message == WM_PRINTCLIENT ? reinterpret_cast<HDC>(wParam) : nullptr, [hwnd](HDC dc) { PaintCheck(hwnd, dc); });
        return 0;
    case WM_ERASEBKGND:
        return 1;
    case BM_SETCHECK:
    case BM_SETSTATE:
    case WM_SETTEXT:
    case WM_ENABLE:
    case WM_SETFOCUS:
    case WM_KILLFOCUS:
    case WM_UPDATEUISTATE:
    case WM_MOUSEMOVE:
    case WM_MOUSELEAVE:
    case WM_LBUTTONDOWN:
    case WM_LBUTTONUP: {
        // the button may draw its new state at once, its own way: drawn again over it, in its dark colors (a move of
        // the mouse only when it changed the hot or pushed state)
        LRESULT before = SendMessageW(hwnd, BM_GETSTATE, 0, 0);
        LRESULT result = DefSubclassProc(hwnd, message, wParam, lParam);
        if (message != WM_MOUSEMOVE || SendMessageW(hwnd, BM_GETSTATE, 0, 0) != before) {
            InvalidateRect(hwnd, nullptr, FALSE);
        }
        return result;
    }
    }
    return DefSubclassProc(hwnd, message, wParam, lParam);
}

// the tab under the mouse of a tab strip drawn dark (TabProc), -1 for none
const wchar_t* const kHotTab = L"InboxClassicHotTab";

// a tab strip in dark, as Settings' and Explorer's dark tabs: its pane a layer over the face with a one-pixel line, the
// selected tab joined to it, the others in quiet words with a tint under the mouse
void PaintTabs(HWND hwnd, HDC dc) {
    RECT client;
    GetClientRect(hwnd, &client);
    FillRect(dc, &client, BackgroundOf(hwnd, dc));
    int count = TabCtrl_GetItemCount(hwnd), selected = TabCtrl_GetCurSel(hwnd);
    RECT first = {};
    TabCtrl_GetItemRect(hwnd, 0, &first);
    RECT pane = {client.left, count ? first.bottom : client.top, client.right, client.bottom};
    HBRUSH paneBrush = TabPaneBrush();
    FillRect(dc, &pane, paneBrush);
    SetDCBrushColor(dc, Color(Role::Line));
    FrameRect(dc, &pane, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
    HGDIOBJ old = SelectObject(dc, reinterpret_cast<HFONT>(SendMessageW(hwnd, WM_GETFONT, 0, 0)));
    SetBkMode(dc, TRANSPARENT);
    auto hot = reinterpret_cast<INT_PTR>(GetPropW(hwnd, kHotTab)) - 1;
    for (int i = 0; i < count; i++) {
        RECT tab = {};
        TabCtrl_GetItemRect(hwnd, i, &tab);
        wchar_t text[128] = L"";
        TCITEMW item = {TCIF_TEXT};
        item.pszText = text;
        item.cchTextMax = static_cast<int>(std::size(text));
        TabCtrl_GetItem(hwnd, i, &item);
        if (i == selected) {
            // over the pane's line, two pixels higher than the others
            tab.top -= Scale(2);
            tab.bottom += 1;
            FillRect(dc, &tab, paneBrush);
            RECT edges[] = {{tab.left, tab.top, tab.right, tab.top + 1}, {tab.left, tab.top, tab.left + 1, tab.bottom - 1},
                            {tab.right - 1, tab.top, tab.right, tab.bottom - 1}};
            for (const RECT& edge : edges) {
                FillRect(dc, &edge, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
            }
        } else if (i == hot) {
            RECT tint = tab;
            InflateRect(&tint, -1, -1);
            RoundFill(dc, tint, FaceTint(14));
        }
        SetTextColor(dc, Color(i == selected ? Role::FaceText : Role::GrayText));
        UINT flags = DT_CENTER | DT_VCENTER | DT_SINGLELINE | (ShowsCues(hwnd, UISF_HIDEACCEL) ? 0 : DT_HIDEPREFIX);
        DrawTextW(dc, text, -1, &tab, flags);
        if (i == selected && GetFocus() == hwnd && ShowsCues(hwnd, UISF_HIDEFOCUS)) {
            RECT focus = tab;
            InflateRect(&focus, -Scale(3), -Scale(3));
            SetTextColor(dc, Color(Role::FaceText));
            DrawFocusRect(dc, &focus);
        }
        SetDCBrushColor(dc, Color(Role::Line));
    }
    SelectObject(dc, old);
}

LRESULT CALLBACK TabProc(HWND hwnd, UINT message, WPARAM wParam, LPARAM lParam, UINT_PTR, DWORD_PTR) {
    switch (message) {
    case WM_PAINT:
    case WM_PRINTCLIENT:
        if (!g_dark) {
            break;
        }
        Buffered(hwnd, message == WM_PRINTCLIENT ? reinterpret_cast<HDC>(wParam) : nullptr, [hwnd](HDC dc) { PaintTabs(hwnd, dc); });
        return 0;
    case WM_ERASEBKGND:
        if (g_dark) {
            return 1;
        }
        break;
    case WM_MOUSEMOVE: {
        if (!g_dark) {
            break;
        }
        TCHITTESTINFO hit = {{GET_X_LPARAM(lParam), GET_Y_LPARAM(lParam)}};
        INT_PTR now = TabCtrl_HitTest(hwnd, &hit) + 1;
        if (now != reinterpret_cast<INT_PTR>(GetPropW(hwnd, kHotTab))) {
            SetPropW(hwnd, kHotTab, reinterpret_cast<HANDLE>(now));
            TRACKMOUSEEVENT track = {sizeof(track), TME_LEAVE, hwnd, 0};
            TrackMouseEvent(&track);
            InvalidateRect(hwnd, nullptr, FALSE);
        }
        break;
    }
    case WM_MOUSELEAVE:
        RemovePropW(hwnd, kHotTab);
        InvalidateRect(hwnd, nullptr, FALSE);
        break;
    case WM_NCDESTROY:
        RemovePropW(hwnd, kHotTab);
        RemoveWindowSubclass(hwnd, TabProc, 0);
        break;
    }
    return DefSubclassProc(hwnd, message, wParam, lParam);
}

// the menu bar in dark (WM_UAHDRAWMENU, WM_UAHDRAWMENUITEM): the face behind it, each item's words light, a rounded tint
// under the mouse or while its menu is open
bool PaintMenuBar(HWND hwnd, UINT message, LPARAM lParam) {
    if (message == WM_UAHDRAWMENU) {
        auto* menu = reinterpret_cast<UahMenu*>(lParam);
        MENUBARINFO bar = {sizeof(bar)};
        if (!GetMenuBarInfo(hwnd, OBJID_MENU, 0, &bar)) {
            return false;
        }
        RECT window;
        GetWindowRect(hwnd, &window);
        OffsetRect(&bar.rcBar, -window.left, -window.top);
        // one pixel more at the bottom: the light line Windows draws under the bar (MenuBarLine)
        bar.rcBar.bottom += 1;
        FillRect(menu->dc, &bar.rcBar, Brush(Role::Face));
        return true;
    }
    auto* draw = reinterpret_cast<UahDrawMenuItem*>(lParam);
    wchar_t text[256] = L"";
    MENUITEMINFOW info = {sizeof(info), MIIM_STRING};
    info.dwTypeData = text;
    info.cch = static_cast<UINT>(std::size(text) - 1);
    GetMenuItemInfoW(draw->menu.menu, static_cast<UINT>(draw->entry.position), TRUE, &info);
    UINT state = draw->item.itemState;
    RECT item = draw->item.rcItem;
    FillRect(draw->item.hDC, &item, Brush(Role::Face));
    if (state & (ODS_HOTLIGHT | ODS_SELECTED)) {
        RECT tint = item;
        InflateRect(&tint, 0, -Scale(2));
        RoundFill(draw->item.hDC, tint, FaceTint((state & ODS_SELECTED) ? 30 : 18));
    }
    bool gray = (state & (ODS_INACTIVE | ODS_GRAYED | ODS_DISABLED)) != 0;
    DWORD flags = DT_CENTER | DT_SINGLELINE | DT_VCENTER | ((state & ODS_NOACCEL) ? DT_HIDEPREFIX : 0);
    if (HTHEME theme = OpenThemeData(hwnd, L"Menu")) {
        DTTOPTS options = {sizeof(options), DTT_TEXTCOLOR};
        options.crText = Color(gray ? Role::GrayText : Role::FaceText);
        DrawThemeTextEx(theme, draw->item.hDC, MENU_BARITEM, MBI_NORMAL, text, -1, flags, &item, &options);
        CloseThemeData(theme);
    } else {
        SetBkMode(draw->item.hDC, TRANSPARENT);
        SetTextColor(draw->item.hDC, Color(gray ? Role::GrayText : Role::FaceText));
        DrawTextW(draw->item.hDC, text, -1, &item, flags);
    }
    return true;
}

// the line Windows draws in light under a menu bar, painted over in the face's color
void MenuBarLine(HWND hwnd) {
    MENUBARINFO bar = {sizeof(bar)};
    if (!GetMenuBarInfo(hwnd, OBJID_MENU, 0, &bar)) {
        return;
    }
    RECT client, window;
    GetClientRect(hwnd, &client);
    MapWindowPoints(hwnd, nullptr, reinterpret_cast<POINT*>(&client), 2);
    GetWindowRect(hwnd, &window);
    OffsetRect(&client, -window.left, -window.top);
    RECT line = {client.left, client.top - 1, client.right, client.top};
    HDC dc = GetWindowDC(hwnd);
    FillRect(dc, &line, Brush(Role::Face));
    ReleaseDC(hwnd, dc);
}

// the colors a window gives its controls in dark: what it chose itself stays, but what it left to Windows (the
// system's light brushes) becomes the window's or the face's dark one, and the words light unless it chose a color
LRESULT DarkControlColor(HWND hwnd, UINT message, WPARAM wParam, LPARAM lParam) {
    auto dc = reinterpret_cast<HDC>(wParam);
    Role back = message == WM_CTLCOLOREDIT ? Role::Field : message == WM_CTLCOLORLISTBOX ? Role::Window : Role::Face;
    Role ink = back == Role::Face ? Role::FaceText : Role::Text;
    SetTextColor(dc, Color(ink));
    SetBkColor(dc, Color(back));
    LRESULT result = DefSubclassProc(hwnd, message, wParam, lParam);
    auto brush = reinterpret_cast<HBRUSH>(result);
    if (brush && brush != GetSysColorBrush(COLOR_WINDOW) && brush != GetSysColorBrush(COLOR_BTNFACE)) {
        return result;
    }
    SetTextColor(dc, Color(ink));
    SetBkColor(dc, Color(back));
    return reinterpret_cast<LRESULT>(Brush(back));
}

// a list's dark theme draws a line down between its columns (the light one of Common Controls 6 none, as File
// Explorer's lists have none): its background painted over, under the header, before its rows are drawn
void CoverColumnLines(NMCUSTOMDRAW* draw) {
    if (draw->hdr.code != NM_CUSTOMDRAW || draw->dwDrawStage != CDDS_PREPAINT || !ClassIs(draw->hdr.hwndFrom, WC_LISTVIEWW)) {
        return;
    }
    RECT area = draw->rc;
    if (HWND header = ListView_GetHeader(draw->hdr.hwndFrom); header && IsWindowVisible(header)) {
        RECT bar;
        GetWindowRect(header, &bar);
        MapWindowPoints(nullptr, draw->hdr.hwndFrom, reinterpret_cast<POINT*>(&bar), 2);
        area.top = std::max(area.top, bar.bottom);
    }
    FillRect(draw->hdc, &area, Brush(Role::Window));
}

// every window of the app's own classes: in dark its controls' colors, its menu bar and its title bar
LRESULT CALLBACK AppProc(HWND hwnd, UINT message, WPARAM wParam, LPARAM lParam, UINT_PTR, DWORD_PTR) {
    switch (message) {
    case WM_CREATE:
        return CreatedDark(hwnd, wParam, lParam);
    case WM_CTLCOLOREDIT:
    case WM_CTLCOLORLISTBOX:
    case WM_CTLCOLORSTATIC:
    case WM_CTLCOLORBTN:
    case WM_CTLCOLORDLG:
        if (g_dark) {
            return DarkControlColor(hwnd, message, wParam, lParam);
        }
        break;
    case WM_NOTIFY:
        if (g_dark) {
            CoverColumnLines(reinterpret_cast<NMCUSTOMDRAW*>(lParam));
        }
        break;
    case WM_UAHDRAWMENU:
    case WM_UAHDRAWMENUITEM:
        if (g_dark && PaintMenuBar(hwnd, message, lParam)) {
            return TRUE;
        }
        break;
    case WM_NCPAINT:
    case WM_NCACTIVATE: {
        if (!g_dark || !GetMenu(hwnd)) {
            break;
        }
        LRESULT result = DefSubclassProc(hwnd, message, wParam, lParam);
        MenuBarLine(hwnd);
        return result;
    }
    case WM_NCDESTROY:
        RemovePropW(hwnd, kDecorated);
        RemoveWindowSubclass(hwnd, AppProc, 0);
        break;
    }
    return DefSubclassProc(hwnd, message, wParam, lParam);
}

// whether a window of this class has its own themed frame: a field (Edit, RichEdit) or a combo box
bool ThemesItsFrame(HWND window) {
    wchar_t name[64] = L"";
    GetClassNameW(window, name, static_cast<int>(std::size(name)));
    std::wstring_view view(name);
    return view.ends_with(L"Edit") || view.ends_with(L"EDIT") || _wcsicmp(name, L"ComboBox") == 0;
}

// every window the window thread makes: one of a class with a background of look's gets EraseProc, one with
// a client edge Windows does not theme FlatEdgeProc, a group box GroupProc, an etched line RuleProc, a status bar
// StatusProc, and the window of a toolbar ToolbarHostProc; for dark mode one of the app's classes AppProc, a check box
// or radio button CheckProc, a tab strip TabProc, and the other controls ControlProc
LRESULT CALLBACK CreateHook(int code, WPARAM wParam, LPARAM lParam) {
    if (code == HCBT_CREATEWND) {
        auto* window = reinterpret_cast<HWND>(wParam);
        auto background = reinterpret_cast<HBRUSH>(GetClassLongPtrW(window, GCLP_HBRBACKGROUND));
        if (auto found = std::find(g_backgrounds.begin(), g_backgrounds.end(), background); background && found != g_backgrounds.end()) {
            SetWindowSubclass(window, EraseProc, 0, static_cast<DWORD_PTR>(found - g_backgrounds.begin()));
        }
        const CREATESTRUCTW* create = reinterpret_cast<CBT_CREATEWNDW*>(lParam)->lpcs;
        if ((create->dwExStyle & WS_EX_CLIENTEDGE) && !ThemesItsFrame(window)) {
            SetWindowSubclass(window, FlatEdgeProc, 0, 0);
        }
        wchar_t name[32] = L"";
        GetClassNameW(window, name, static_cast<int>(std::size(name)));
        if (_wcsicmp(name, L"Button") == 0 && (create->style & BS_TYPEMASK) == BS_GROUPBOX) {
            SetWindowSubclass(window, GroupProc, 0, 0);
        } else if (_wcsicmp(name, L"Static") == 0 && (create->style & SS_TYPEMASK) == SS_ETCHEDHORZ) {
            SetWindowSubclass(window, RuleProc, 0, 0);
        } else if (_wcsicmp(name, STATUSCLASSNAMEW) == 0) {
            SetWindowSubclass(window, StatusProc, 0, 0);
        } else if (_wcsicmp(name, TOOLBARCLASSNAMEW) == 0 && create->hwndParent) {
            SetWindowSubclass(create->hwndParent, ToolbarHostProc, 0, 0);
        }
        if (!g_api.loaded || InSystemDialog(create->hwndParent)) {
            return CallNextHookEx(g_createHook, code, wParam, lParam);
        }
        LONG type = create->style & BS_TYPEMASK;
        if (AppClass(name)) {
            SetWindowSubclass(window, AppProc, 0, 0);
        } else if (_wcsicmp(name, WC_BUTTONW) == 0 && !(create->style & BS_PUSHLIKE) &&
                   (type == BS_CHECKBOX || type == BS_AUTOCHECKBOX || type == BS_3STATE || type == BS_AUTO3STATE ||
                    type == BS_RADIOBUTTON || type == BS_AUTORADIOBUTTON)) {
            SetWindowSubclass(window, CheckProc, 0, 0);
            SetWindowSubclass(window, ControlProc, 0, 0);
        } else if (_wcsicmp(name, WC_TABCONTROLW) == 0) {
            SetWindowSubclass(window, TabProc, 0, 0);
        } else {
            SetWindowSubclass(window, ControlProc, 0, 0);
        }
    }
    return CallNextHookEx(g_createHook, code, wParam, lParam);
}

}  // namespace

HFONT Semibold(HFONT font) {
    return SemiboldOf(font);
}

void Start() {
    BufferedPaintInit();
    LoadDarkApi();
    g_createHook = SetWindowsHookExW(WH_CBT, CreateHook, nullptr, GetCurrentThreadId());
}

bool Dark() {
    Get();
    return g_dark;
}

void OnChange(void (*listener)()) {
    if (std::find(g_listeners.begin(), g_listeners.end(), listener) == g_listeners.end()) {
        g_listeners.push_back(listener);
    }
}

COLORREF Color(Role role) {
    return Get().colors[Index(role)];
}

HBRUSH Brush(Role role) {
    return Get().brushes[Index(role)];
}

HBRUSH ClassBackground(Role role) {
    // a brush of the class's own, which its windows never paint with: they erase with the role's brush of the moment
    // (EraseProc)
    HBRUSH& brush = g_backgrounds[Index(role)];
    if (!brush) {
        brush = CreateSolidBrush(Color(role));
    }
    return brush;
}

namespace {

void Fill(HDC dc, const RECT& rect, COLORREF color) {
    SetDCBrushColor(dc, color);
    FillRect(dc, &rect, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
}

// a rounded rectangle of `color`, as Windows 11 tints a button under the mouse
void RoundFill(HDC dc, const RECT& rect, COLORREF color) {
    SetDCBrushColor(dc, color);
    HGDIOBJ brush = SelectObject(dc, GetStockObject(DC_BRUSH));
    HGDIOBJ pen = SelectObject(dc, GetStockObject(NULL_PEN));
    int round = Scale(4);
    RoundRect(dc, rect.left, rect.top, rect.right + 1, rect.bottom + 1, round, round);
    SelectObject(dc, pen);
    SelectObject(dc, brush);
}

}  // namespace

void Frame(HDC dc, const RECT& rect, Edge kind) {
    RECT box = rect;
    switch (kind) {
    case Edge::Pressed:
        RoundFill(dc, box, FaceTint(24));
        return;
    case Edge::Raised:
        // a caption bar: a line under it
        box.top = box.bottom - 1;
        Fill(dc, box, Color(Role::Line));
        return;
    case Edge::Etched:
    case Edge::Sunken: {
        // a card: one line with corners of 4 pixels, as Windows 11's
        HGDIOBJ brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
        HGDIOBJ pen = SelectObject(dc, GetStockObject(DC_PEN));
        SetDCPenColor(dc, Color(Role::Line));
        RoundRect(dc, box.left, box.top, box.right, box.bottom, Scale(8), Scale(8));
        SelectObject(dc, pen);
        SelectObject(dc, brush);
        return;
    }
    case Edge::Rule:
        box.bottom = box.top + 1;
        Fill(dc, box, Color(Role::Line));
        return;
    }
}

namespace {

// the property of a control while the mouse is over it (TrackHover)
const wchar_t* const kHot = L"InboxClassicHot";

LRESULT CALLBACK HoverProc(HWND hwnd, UINT message, WPARAM wParam, LPARAM lParam, UINT_PTR, DWORD_PTR) {
    switch (message) {
    case WM_MOUSEMOVE:
        if (!GetPropW(hwnd, kHot)) {
            SetPropW(hwnd, kHot, reinterpret_cast<HANDLE>(1));
            TRACKMOUSEEVENT track = {sizeof(track), TME_LEAVE, hwnd, 0};
            TrackMouseEvent(&track);
            InvalidateRect(hwnd, nullptr, FALSE);
        }
        break;
    case WM_MOUSELEAVE:
        RemovePropW(hwnd, kHot);
        InvalidateRect(hwnd, nullptr, FALSE);
        break;
    case WM_NCDESTROY:
        RemovePropW(hwnd, kHot);
        RemoveWindowSubclass(hwnd, HoverProc, 0);
        break;
    }
    return DefSubclassProc(hwnd, message, wParam, lParam);
}

}  // namespace

RECT FlatButton(const DRAWITEMSTRUCT& item, bool pressed, Role back) {
    RECT face = item.rcItem;
    FillRect(item.hDC, &face, Brush(back));
    // no edge: a tint under the mouse, a deeper one held down, and the content where it is
    if (pressed || Hot(item.hwndItem)) {
        RECT tint = face;
        InflateRect(&tint, -1, -1);
        RoundFill(item.hDC, tint, Mix(Color(back), Color(Role::Text), pressed ? 24 : 12));
    }
    return face;
}

void PushButtonFace(const DRAWITEMSTRUCT& item, bool pushed, HWND partner) {
    RECT face = item.rcItem;
    HTHEME theme = OpenThemeData(item.hwndItem, L"Button");
    if (!theme) {
        DrawFrameControl(item.hDC, &face, DFC_BUTTON, DFCS_BUTTONPUSH | (pushed ? DFCS_PUSHED : 0));
        return;
    }
    int state = (item.itemState & ODS_DISABLED) ? PBS_DISABLED : pushed ? PBS_PRESSED : Hot(item.hwndItem) ? PBS_HOT : PBS_NORMAL;
    DrawThemeParentBackground(item.hwndItem, item.hDC, &face);
    // a split button's part: the whole button drawn, cut to this part, and the line between the parts
    RECT whole = face;
    bool divider = false;
    if (partner) {
        RECT other;
        GetWindowRect(partner, &other);
        MapWindowPoints(nullptr, item.hwndItem, reinterpret_cast<POINT*>(&other), 2);
        UnionRect(&whole, &face, &other);
        divider = other.right <= face.left;
    }
    int saved = SaveDC(item.hDC);
    IntersectClipRect(item.hDC, face.left, face.top, face.right, face.bottom);
    DrawThemeBackground(theme, item.hDC, BP_PUSHBUTTON, state, &whole, nullptr);
    RestoreDC(item.hDC, saved);
    if (divider) {
        RECT line = {face.left, face.top + Scale(5), face.left + 1, face.bottom - Scale(5)};
        SetDCBrushColor(item.hDC, Color(Role::Line));
        FillRect(item.hDC, &line, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
    }
    CloseThemeData(theme);
}

void TrackHover(HWND control) {
    if (control) {
        SetWindowSubclass(control, HoverProc, 0, 0);
    }
}

bool Hot(HWND control) {
    return GetPropW(control, kHot) != nullptr;
}

namespace {

BOOL CALLBACK ThemeChild(HWND window, LPARAM) {
    ThemeControl(window);
    return TRUE;
}

// a window of the thread and its controls in the mode of the moment, and drawn again
BOOL CALLBACK FollowMode(HWND window, LPARAM) {
    if (InSystemDialog(window)) {
        return TRUE;
    }
    ThemeControl(window);
    if (auto kind = reinterpret_cast<INT_PTR>(GetPropW(window, kDecorated))) {
        DecorateWindow(window, static_cast<WindowKind>(kind - 1));
    }
    EnumChildWindows(window, ThemeChild, 0);
    RedrawWindow(window, nullptr, nullptr, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME);
    return TRUE;
}

}  // namespace

void SetAppearance(PeAppearance appearance) {
    g_appearance = appearance;
    if (g_api.loaded) {
        g_api.setPreferredAppMode(PreferredAppMode());
    }
    if (g_built) {
        Refresh();
    }
}

void Refresh() {
    bool dark = false;
    Colors colors = CurrentColors(dark);
    if (g_built && colors == g_palette.colors && dark == g_dark) {
        return;
    }
    bool redraw = g_built;
    if (g_api.loaded && dark != g_dark) {
        // the menus and scroll bars in the new mode
        g_api.refreshPolicy();
        g_api.flushMenuThemes();
    }
    Build(colors, dark);
    if (redraw) {
        for (auto listener : g_listeners) {
            listener();
        }
        EnumThreadWindows(GetCurrentThreadId(), FollowMode, 0);
    }
}

// ---- the windows and controls ----

namespace {

// the attributes of Windows 11's SDK, for the older SDKs this builds with too
constexpr DWORD kCornerPreference = 33;  // DWMWA_WINDOW_CORNER_PREFERENCE
constexpr DWORD kCaptionColor = 35;      // DWMWA_CAPTION_COLOR
constexpr int kCornersSmall = 3;         // DWMWCP_ROUNDSMALL

// the dotted focus rectangle of a control left out until the keyboard is used, as Windows 11's own lists have it
void HideFocusUntilKeys(HWND control) {
    SendMessageW(control, WM_UPDATEUISTATE, MAKEWPARAM(UIS_SET, UISF_HIDEFOCUS), 0);
}

}  // namespace

void DecorateWindow(HWND window, WindowKind kind) {
    if (!window) {
        return;
    }
    SetPropW(window, kDecorated, reinterpret_cast<HANDLE>(static_cast<INT_PTR>(kind) + 1));
    // refused before Windows 11, which then draws its own frame as before
    if (kind == WindowKind::Popup) {
        int corners = kCornersSmall;
        DwmSetWindowAttribute(window, kCornerPreference, &corners, sizeof(corners));
        return;
    }
    // one surface from the title bar through the menu bar to the command bar, as Notepad's: the panes paint opaque
    // with GDI, so Mica could only tint the title bar and the menu bar apart from the bar under them. The caption in
    // the face's color, and the menu bar on it
    // command bar, light or dark (the caption's words and buttons light over a dark face)
    DarkTitle(window);
    COLORREF caption = Color(Role::Face);
    DwmSetWindowAttribute(window, kCaptionColor, &caption, sizeof(caption));
    if (HMENU bar = GetMenu(window)) {
        MENUINFO info = {sizeof(info), MIM_BACKGROUND};
        info.hbrBack = Brush(Role::Face);
        SetMenuInfo(bar, &info);
        DrawMenuBar(window);
    }
}

void CircleOff(HDC dc, const RECT& box, COLORREF outside) {
    int size = box.right - box.left;
    if (size <= 0 || box.bottom - box.top != size) {
        return;
    }
    BITMAPINFO info = {};
    info.bmiHeader = {sizeof(BITMAPINFOHEADER), size, -size, 1, 32, BI_RGB};
    void* bits = nullptr;
    HBITMAP square = CreateDIBSection(nullptr, &info, DIB_RGB_COLORS, &bits, nullptr, 0);
    HDC memory = CreateCompatibleDC(dc);
    if (!square || !memory) {
        if (square) {
            DeleteObject(square);
        }
        if (memory) {
            DeleteDC(memory);
        }
        return;
    }
    HGDIOBJ old = SelectObject(memory, square);
    BitBlt(memory, 0, 0, size, size, dc, box.left, box.top, SRCCOPY);
    GdiFlush();
    // each pixel's share inside the circle, from its center's distance to the circle's (half a pixel of blending)
    double radius = size / 2.0;
    auto* pixel = static_cast<BYTE*>(bits);
    const BYTE around[3] = {GetBValue(outside), GetGValue(outside), GetRValue(outside)};
    for (int y = 0; y < size; y++) {
        for (int x = 0; x < size; x++, pixel += 4) {
            double dx = x + 0.5 - radius, dy = y + 0.5 - radius;
            double inside = std::clamp(radius - std::sqrt(dx * dx + dy * dy) + 0.5, 0.0, 1.0);
            for (int channel = 0; channel < 3; channel++) {
                pixel[channel] = static_cast<BYTE>(pixel[channel] * inside + around[channel] * (1 - inside) + 0.5);
            }
        }
    }
    BitBlt(dc, box.left, box.top, size, size, memory, 0, 0, SRCCOPY);
    SelectObject(memory, old);
    DeleteObject(square);
    DeleteDC(memory);
}

void RoundEdge(HWND window) {
    if (window) {
        SetPropW(window, kRound, reinterpret_cast<HANDLE>(1));
    }
}

void ThemeTree(HWND tree) {
    ThemeControl(tree);
    // a whole row selected, as Explorer's navigation pane: it can not have lines
    SetWindowLongPtrW(tree, GWL_STYLE, (GetWindowLongPtrW(tree, GWL_STYLE) & ~TVS_HASLINES) | TVS_FULLROWSELECT);
    DWORD extended = TVS_EX_DOUBLEBUFFER | TVS_EX_FADEINOUTEXPANDOS;
    SendMessageW(tree, TVM_SETEXTENDEDSTYLE, extended, extended);
    HideFocusUntilKeys(tree);
}

bool NavigationRow(NMTVCUSTOMDRAW* draw) {
    UINT state = draw->nmcd.uItemState;
    bool selected = (state & CDIS_SELECTED) != 0, hot = (state & CDIS_HOT) != 0;
    draw->nmcd.uItemState &= ~(CDIS_SELECTED | CDIS_HOT | CDIS_FOCUS);
    draw->clrText = Color(Role::Text);
    if (!selected && !hot) {
        draw->clrTextBk = Color(Role::Window);
        return false;
    }
    COLORREF tint = Mix(Color(Role::Window), Color(Role::Text), selected ? 18 : 10);
    RECT row = draw->nmcd.rc;
    InflateRect(&row, -Scale(4), -1);
    RoundFill(draw->nmcd.hdc, row, tint);
    draw->clrTextBk = tint;
    return selected;
}

void NavigationMarker(const NMTVCUSTOMDRAW* draw) {
    auto item = reinterpret_cast<HTREEITEM>(draw->nmcd.dwItemSpec);
    if (!(TreeView_GetItemState(draw->nmcd.hdr.hwndFrom, item, TVIS_SELECTED) & TVIS_SELECTED)) {
        return;
    }
    RECT row = draw->nmcd.rc;
    int height = Scale(16);
    RECT bar = {row.left + Scale(5), (row.top + row.bottom - height) / 2, row.left + Scale(8), (row.top + row.bottom + height) / 2};
    RoundFill(draw->nmcd.hdc, bar, Color(Role::Accent));
}

void ThemeList(HWND list) {
    // the list view's own theme of Common Controls 6, not Explorer's: that one (and ItemsView) draws a line down
    // between the columns of every row, which File Explorer's lists have none of
    // (in dark Explorer's dark theme: the only one with dark scroll bars and a dark header)
    ThemeControl(list);
    ListView_SetExtendedListViewStyleEx(list, LVS_EX_DOUBLEBUFFER, LVS_EX_DOUBLEBUFFER);
    HideFocusUntilKeys(list);
}

HBRUSH TabPaneBrush() {
    Get();
    if (g_paneBrush) {
        return g_paneBrush;
    }
    // dark: a layer over the face (TabProc draws the strip); light: the pane drawn once off screen and its middle read
    // (again after the colors change), as the theme names no color
    COLORREF color = g_dark ? dark::kPane : Color(Role::Window);
    if (HTHEME theme = g_dark ? nullptr : OpenThemeData(nullptr, L"Tab")) {
        HDC screen = GetDC(nullptr);
        HDC memory = CreateCompatibleDC(screen);
        HBITMAP bitmap = CreateCompatibleBitmap(screen, 32, 32);
        HGDIOBJ old = SelectObject(memory, bitmap);
        RECT pane = {0, 0, 32, 32};
        DrawThemeBackground(theme, memory, TABP_PANE, 0, &pane, nullptr);
        color = GetPixel(memory, 16, 16);
        SelectObject(memory, old);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(nullptr, screen);
        CloseThemeData(theme);
    }
    g_paneBrush = CreateSolidBrush(color);
    return g_paneBrush;
}

}  // namespace look
