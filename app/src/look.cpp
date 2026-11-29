// The palette of the self-drawn parts (look.h): Classic, the system's colors and 3D edges.

#include "look.h"

#include <array>

#include "app.h"

namespace look {

namespace {

constexpr size_t kRoles = static_cast<size_t>(Role::Count);

// the system color of each role in Classic, in the order of Role; -1 for one mixed from others
constexpr std::array<int, kRoles> kClassic = {
    COLOR_WINDOW,     COLOR_WINDOWTEXT,    COLOR_BTNFACE, COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_BTNSHADOW,
    COLOR_HIGHLIGHT,  COLOR_HIGHLIGHTTEXT, COLOR_BTNFACE, COLOR_BTNTEXT, -1,             COLOR_HOTLIGHT,
    COLOR_BTNFACE,    COLOR_WINDOW,        COLOR_INFOBK,  COLOR_INFOTEXT, COLOR_MENU,
};

struct Palette {
    std::array<COLORREF, kRoles> colors = {};
    std::array<HBRUSH, kRoles> brushes = {};
    // the brushes made here, deleted when the palette is built again; the system's own are not
    std::array<bool, kRoles> owned = {};
    bool built = false;
};

Palette g_palette;

size_t Index(Role role) {
    return static_cast<size_t>(role);
}

COLORREF ClassicColor(Role role) {
    if (role == Role::HotRow) {
        return MixColors(GetSysColor(COLOR_WINDOW), GetSysColor(COLOR_BTNFACE), 128);
    }
    return GetSysColor(kClassic[Index(role)]);
}

Palette BuildClassic() {
    Palette palette;
    for (size_t i = 0; i < kRoles; ++i) {
        auto role = static_cast<Role>(i);
        palette.colors[i] = ClassicColor(role);
        palette.owned[i] = kClassic[i] < 0;
        palette.brushes[i] = palette.owned[i] ? CreateSolidBrush(palette.colors[i]) : GetSysColorBrush(kClassic[i]);
    }
    palette.built = true;
    return palette;
}

void Release(Palette& palette) {
    for (size_t i = 0; i < kRoles; ++i) {
        if (palette.owned[i] && palette.brushes[i]) {
            DeleteObject(palette.brushes[i]);
        }
    }
}

const Palette& Get(bool rebuild) {
    if (!g_palette.built || rebuild) {
        Palette next = BuildClassic();
        Release(g_palette);
        g_palette = next;
    }
    return g_palette;
}

BOOL CALLBACK Redraw(HWND window, LPARAM) {
    RedrawWindow(window, nullptr, nullptr, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME);
    return TRUE;
}

}  // namespace

Look Current() {
    return Look::Classic;
}

COLORREF Color(Role role) {
    return Get(false).colors[Index(role)];
}

HBRUSH Brush(Role role) {
    return Get(false).brushes[Index(role)];
}

HBRUSH ClassBackground(Role role) {
    int system = kClassic[Index(role)];
    return system < 0 ? Brush(role) : reinterpret_cast<HBRUSH>(static_cast<INT_PTR>(system + 1));
}

void Frame(HDC dc, const RECT& rect, Edge kind) {
    RECT box = rect;
    switch (kind) {
    case Edge::Pressed:
        DrawEdge(dc, &box, BDR_SUNKENOUTER, BF_RECT);
        break;
    case Edge::Raised:
        DrawEdge(dc, &box, BDR_RAISEDINNER, BF_RECT);
        break;
    case Edge::Etched:
        DrawEdge(dc, &box, EDGE_ETCHED, BF_RECT);
        break;
    case Edge::Rule:
        DrawEdge(dc, &box, EDGE_ETCHED, BF_TOP);
        break;
    case Edge::Sunken:
        DrawEdge(dc, &box, EDGE_SUNKEN, BF_RECT);
        break;
    }
}

void Refresh() {
    std::array<COLORREF, kRoles> before = g_palette.colors;
    bool built = g_palette.built;
    if (Get(true).colors != before && built) {
        EnumThreadWindows(GetCurrentThreadId(), Redraw, 0);
    }
}

}  // namespace look
