// The palette of the self-drawn parts (look.h): Classic, the system's colors and 3D edges.

#include "look.h"

#include <array>

#include "app.h"

namespace look {

namespace {

constexpr size_t kRoles = static_cast<size_t>(Role::Count);
// a role mixed from others rather than one system color
constexpr int kMixed = -1;

// the system color of each role in Classic, in the order of Role
constexpr std::array<int, kRoles> kClassic = {
    COLOR_WINDOW,        COLOR_WINDOWTEXT, COLOR_BTNFACE, COLOR_BTNTEXT,  COLOR_GRAYTEXT, COLOR_BTNSHADOW,
    COLOR_BTNFACE,       COLOR_HIGHLIGHT,  COLOR_HIGHLIGHTTEXT, COLOR_BTNFACE, COLOR_BTNTEXT, kMixed,
    COLOR_HOTLIGHT,      COLOR_BTNFACE,    COLOR_WINDOW,  COLOR_INFOBK,   COLOR_INFOTEXT, COLOR_MENU,
};

// DrawEdge's edge and sides of each Edge, in its order
struct EdgeStyle {
    UINT edge;
    UINT sides;
};
constexpr std::array<EdgeStyle, 5> kEdges = {{
    {BDR_SUNKENOUTER, BF_RECT},
    {BDR_RAISEDINNER, BF_RECT},
    {EDGE_ETCHED, BF_RECT},
    {EDGE_ETCHED, BF_TOP},
    {EDGE_SUNKEN, BF_RECT},
}};

using Colors = std::array<COLORREF, kRoles>;

struct Palette {
    Colors colors = {};
    std::array<HBRUSH, kRoles> brushes = {};
    // the brushes made here, deleted when the palette is built again; the system's own are not
    std::array<bool, kRoles> owned = {};
};

Palette g_palette;
bool g_built = false;

size_t Index(Role role) {
    return static_cast<size_t>(role);
}

Colors ClassicColors() {
    Colors colors = {};
    for (size_t i = 0; i < kRoles; ++i) {
        colors[i] = kClassic[i] == kMixed ? 0 : GetSysColor(kClassic[i]);
    }
    // the row under the mouse: halfway from the window to the face
    colors[Index(Role::HotRow)] = MixColors(colors[Index(Role::Window)], colors[Index(Role::Face)], 128);
    return colors;
}

void Build(const Colors& colors) {
    for (size_t i = 0; i < kRoles; ++i) {
        if (g_palette.owned[i]) {
            DeleteObject(g_palette.brushes[i]);
        }
        g_palette.colors[i] = colors[i];
        g_palette.owned[i] = kClassic[i] == kMixed;
        g_palette.brushes[i] = g_palette.owned[i] ? CreateSolidBrush(colors[i]) : GetSysColorBrush(kClassic[i]);
    }
    g_built = true;
}

const Palette& Get() {
    if (!g_built) {
        Build(ClassicColors());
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
    return Get().colors[Index(role)];
}

HBRUSH Brush(Role role) {
    return Get().brushes[Index(role)];
}

HBRUSH ClassBackground(Role role) {
    int system = kClassic[Index(role)];
    return system == kMixed ? Brush(role) : reinterpret_cast<HBRUSH>(static_cast<INT_PTR>(system + 1));
}

void Frame(HDC dc, const RECT& rect, Edge kind) {
    RECT box = rect;
    const EdgeStyle& style = kEdges[static_cast<size_t>(kind)];
    DrawEdge(dc, &box, style.edge, style.sides);
}

void Refresh() {
    Colors colors = ClassicColors();
    if (g_built && colors == g_palette.colors) {
        return;
    }
    bool redraw = g_built;
    Build(colors);
    if (redraw) {
        EnumThreadWindows(GetCurrentThreadId(), Redraw, 0);
    }
}

}  // namespace look
