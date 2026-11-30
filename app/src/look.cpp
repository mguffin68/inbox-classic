// The palette of the self-drawn parts (look.h): Windows 11's light colors with the user's accent (the system's under
// high contrast), one-pixel lines and rounded corners, and the conventions of Windows 11's windows and controls.

#include "look.h"

#include <array>
#include <algorithm>
#include <string>
#include <unordered_map>
#include <string_view>

#include <dwmapi.h>
#include <uxtheme.h>
#include <vssym32.h>

#include "app.h"

namespace look {

namespace {

constexpr size_t kRoles = static_cast<size_t>(Role::Count);
// a role mixed from others (or a color of its own) rather than one system color
constexpr int kMixed = -1;

// the system color of each role under high contrast, in the order of Role
constexpr std::array<int, kRoles> kSystem = {
    COLOR_WINDOW,        COLOR_WINDOWTEXT, COLOR_BTNFACE, COLOR_BTNTEXT,  COLOR_GRAYTEXT, COLOR_BTNSHADOW,
    COLOR_BTNFACE,       COLOR_HIGHLIGHT,  COLOR_HIGHLIGHTTEXT, COLOR_BTNFACE, COLOR_BTNTEXT, kMixed,
    COLOR_HOTLIGHT,      COLOR_WINDOW,     COLOR_INFOBK,  COLOR_INFOTEXT, COLOR_INFOTEXT, COLOR_MENU,
    // the security bar's tones: colors of their own
    kMixed, kMixed, kMixed, kMixed, kMixed, kMixed, kMixed, kMixed, kMixed, kMixed, kMixed, kMixed,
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
// the brush of a tab strip's pane (TabPaneBrush), made again after the colors change
HBRUSH g_paneBrush = nullptr;

size_t Index(Role role) {
    return static_cast<size_t>(role);
}

// the security bar's tones, those of the labels of a message's parts (pe-html secure.rs), each frame faded toward its
// fill as Windows 11's info bars have it
void ToneColors(Colors& colors) {
    const std::pair<Role, COLORREF> tones[] = {
        {Role::VerifiedFrame, RGB(0x2e, 0x7d, 0x32)}, {Role::VerifiedFill, RGB(0xe8, 0xf5, 0xe9)}, {Role::VerifiedText, RGB(0x1b, 0x5e, 0x20)},
        {Role::GoodFrame, RGB(0x1f, 0x5f, 0xae)},     {Role::GoodFill, RGB(0xe6, 0xee, 0xfa)},     {Role::GoodText, RGB(0x17, 0x4a, 0x87)},
        {Role::WarningFrame, RGB(0xb2, 0x6a, 0x00)},  {Role::WarningFill, RGB(0xff, 0xf4, 0xe0)},  {Role::WarningText, RGB(0x7a, 0x48, 0x00)},
        {Role::NeutralFrame, RGB(0x9e, 0x9e, 0x9e)},  {Role::NeutralFill, RGB(0xf2, 0xf2, 0xf2)},  {Role::NeutralText, RGB(0x44, 0x44, 0x44)},
    };
    for (auto [role, color] : tones) {
        colors[Index(role)] = color;
    }
    for (auto [frame, fill] : {std::pair{Role::VerifiedFrame, Role::VerifiedFill}, std::pair{Role::GoodFrame, Role::GoodFill},
                               std::pair{Role::WarningFrame, Role::WarningFill}, std::pair{Role::NeutralFrame, Role::NeutralFill}}) {
        colors[Index(frame)] = Mix(colors[Index(frame)], colors[Index(fill)], 128);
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

// the user's accent and its darker step (Settings > Personalization > Colors), Windows' blue when it names none
std::pair<COLORREF, COLORREF> Accent() {
    BYTE palette[32] = {};
    DWORD size = sizeof(palette);
    if (RegGetValueW(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent", L"AccentPalette",
                     RRF_RT_REG_BINARY, nullptr, palette, &size) != ERROR_SUCCESS ||
        size < sizeof(palette)) {
        return {light::kAccent, light::kAccentDark};
    }
    // eight colors, light to dark, as R, G, B and a byte unused: the accent is the fourth, its darker step the fifth
    auto at = [&](int i) { return RGB(palette[i * 4], palette[i * 4 + 1], palette[i * 4 + 2]); };
    return {at(3), at(4)};
}

// Windows 11's light colors (lookrules.h) with the user's accent
Colors LightColors() {
    Colors colors = {};
    ToneColors(colors);
    auto [accent, accentDark] = Accent();
    auto set = [&](Role role, COLORREF color) { colors[Index(role)] = color; };
    set(Role::Window, GetSysColor(COLOR_WINDOW));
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
    return colors;
}

void Build(const Colors& colors) {
    if (g_paneBrush) {
        DeleteObject(g_paneBrush);
        g_paneBrush = nullptr;
    }
    for (size_t i = 0; i < kRoles; ++i) {
        if (g_palette.owned[i]) {
            DeleteObject(g_palette.brushes[i]);
        }
        int system = i == Index(Role::Window) ? COLOR_WINDOW : i == Index(Role::Face) ? COLOR_BTNFACE : kMixed;
        g_palette.colors[i] = colors[i];
        g_palette.owned[i] = system == kMixed;
        g_palette.brushes[i] = g_palette.owned[i] ? CreateSolidBrush(colors[i]) : GetSysColorBrush(system);
    }
    g_built = true;
}

Colors CurrentColors() {
    return HighContrast() ? SystemColors() : LightColors();
}

const Palette& Get() {
    if (!g_built) {
        Build(CurrentColors());
    }
    return g_palette;
}

BOOL CALLBACK Redraw(HWND window, LPARAM) {
    RedrawWindow(window, nullptr, nullptr, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME);
    return TRUE;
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
            SetDCPenColor(dc, Color(Role::Window));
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

// a group box: no frame, its title a semibold heading over the controls, as Windows 11's settings have it
LRESULT CALLBACK GroupProc(HWND hwnd, UINT message, WPARAM wParam, LPARAM lParam, UINT_PTR, DWORD_PTR) {
    switch (message) {
    case WM_PAINT: {
        PAINTSTRUCT paint;
        HDC dc = BeginPaint(hwnd, &paint);
        RECT area;
        GetClientRect(hwnd, &area);
        // what the window it lies on paints its controls on (the pane of a tab strip, a dialog's face)
        auto brush = reinterpret_cast<HBRUSH>(SendMessageW(GetParent(hwnd), WM_CTLCOLORSTATIC, reinterpret_cast<WPARAM>(dc),
                                                           reinterpret_cast<LPARAM>(hwnd)));
        FillRect(dc, &area, brush ? brush : Brush(Role::Face));
        HGDIOBJ old = SelectObject(dc, SemiboldOf(reinterpret_cast<HFONT>(SendMessageW(hwnd, WM_GETFONT, 0, 0))));
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, Color(IsWindowEnabled(hwnd) ? Role::FaceText : Role::GrayText));
        std::wstring text = TextOf(hwnd);
        DrawTextW(dc, text.c_str(), static_cast<int>(text.size()), &area, DT_LEFT | DT_TOP | DT_SINGLELINE | DT_HIDEPREFIX);
        SelectObject(dc, old);
        EndPaint(hwnd, &paint);
        return 0;
    }
    case WM_SETTEXT:
    case WM_ENABLE: {
        // the button draws its frame again as it takes them: drawn as a heading again after it
        LRESULT result = DefSubclassProc(hwnd, message, wParam, lParam);
        InvalidateRect(hwnd, nullptr, TRUE);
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

// an etched line (SS_ETCHEDHORZ): one pixel in the color of lines, on what it lies on
LRESULT CALLBACK RuleProc(HWND hwnd, UINT message, WPARAM wParam, LPARAM lParam, UINT_PTR, DWORD_PTR) {
    if (message == WM_PAINT) {
        PAINTSTRUCT paint;
        HDC dc = BeginPaint(hwnd, &paint);
        RECT area;
        GetClientRect(hwnd, &area);
        auto brush = reinterpret_cast<HBRUSH>(SendMessageW(GetParent(hwnd), WM_CTLCOLORSTATIC, reinterpret_cast<WPARAM>(dc),
                                                           reinterpret_cast<LPARAM>(hwnd)));
        FillRect(dc, &area, brush ? brush : Brush(Role::Face));
        area.bottom = area.top + 1;
        SetDCBrushColor(dc, Color(Role::Line));
        FillRect(dc, &area, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
        EndPaint(hwnd, &paint);
        return 0;
    }
    if (message == WM_NCDESTROY) {
        RemoveWindowSubclass(hwnd, RuleProc, 0);
    }
    return DefSubclassProc(hwnd, message, wParam, lParam);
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
    if (draw->nmcd.dwDrawStage != CDDS_ITEMPREPAINT) {
        return CDRF_DODEFAULT;
    }
    UINT state = draw->nmcd.uItemState;
    int weight = (state & CDIS_SELECTED) ? 30 : (state & CDIS_CHECKED) ? 22 : (state & CDIS_HOT) ? 14 : 0;
    if (weight && !(state & CDIS_DISABLED)) {
        RECT box = draw->nmcd.rc;
        InflateRect(&box, -1, -1);
        RoundFill(draw->nmcd.hdc, box, Mix(Color(Role::Face), light::kText, weight));
    }
    return TBCDRF_NOBACKGROUND | TBCDRF_NOEDGES | TBCDRF_NOOFFSET | TBCDRF_NOETCHEDEFFECT;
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
// StatusProc, and the window of a toolbar ToolbarHostProc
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
    }
    return CallNextHookEx(g_createHook, code, wParam, lParam);
}

}  // namespace

void Start() {
    g_createHook = SetWindowsHookExW(WH_CBT, CreateHook, nullptr, GetCurrentThreadId());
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
        RoundFill(dc, box, Mix(Color(Role::Face), light::kText, 24));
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
        RoundFill(item.hDC, tint, Mix(Color(back), light::kText, pressed ? 24 : 12));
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

void Refresh() {
    Colors colors = CurrentColors();
    if (g_built && colors == g_palette.colors) {
        return;
    }
    bool redraw = g_built;
    Build(colors);
    if (redraw) {
        EnumThreadWindows(GetCurrentThreadId(), Redraw, 0);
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
    // refused before Windows 11, which then draws its own frame as before
    if (kind == WindowKind::Popup) {
        int corners = kCornersSmall;
        DwmSetWindowAttribute(window, kCornerPreference, &corners, sizeof(corners));
        return;
    }
    // one surface from the title bar through the menu bar to the command bar, as Notepad's: the panes paint opaque
    // with GDI, so Mica could only tint the title bar and the menu bar apart from the bar under them. The caption in
    // the face's color, and the menu bar on it
    COLORREF caption = GetSysColor(COLOR_BTNFACE);
    DwmSetWindowAttribute(window, kCaptionColor, &caption, sizeof(caption));
    if (HMENU bar = GetMenu(window)) {
        MENUINFO info = {sizeof(info), MIM_BACKGROUND};
        info.hbrBack = GetSysColorBrush(COLOR_BTNFACE);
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
    SetWindowTheme(tree, L"Explorer", nullptr);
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
    COLORREF tint = Mix(Color(Role::Window), light::kText, selected ? 18 : 10);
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
    ListView_SetExtendedListViewStyleEx(list, LVS_EX_DOUBLEBUFFER, LVS_EX_DOUBLEBUFFER);
    HideFocusUntilKeys(list);
}

HBRUSH TabPaneBrush() {
    Get();
    if (g_paneBrush) {
        return g_paneBrush;
    }
    // the pane drawn once off screen and its middle read (again after the colors change): the theme names no color
    COLORREF color = Color(Role::Window);
    if (HTHEME theme = OpenThemeData(nullptr, L"Tab")) {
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
