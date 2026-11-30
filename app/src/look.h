// The colors and edges of what the app draws itself, named by what they are for. Classic takes them from the system's
// colors and 3D edges, as Outlook Express drew them; every self-drawn part asks here instead of calling GetSysColor,
// GetSysColorBrush or DrawEdge itself, so that another look is a change to look.cpp alone.
#pragma once

#include <windows.h>

namespace look {

enum class Look { Classic, Modern };

// what a color is for; in Classic each is one system color (named after the role)
enum class Role {
    Window,            // COLOR_WINDOW: lists, fields and the background of what they show
    Text,              // COLOR_WINDOWTEXT
    Face,              // COLOR_BTNFACE: dialogs, panes, buttons
    FaceText,          // COLOR_BTNTEXT
    GrayText,          // COLOR_GRAYTEXT
    Line,              // COLOR_BTNSHADOW: thin frames and rules
    Divider,           // COLOR_BTNFACE: the hairline between the rows of a list
    Selected,          // COLOR_HIGHLIGHT: a selected row while its list has the keyboard
    SelectedText,      // COLOR_HIGHLIGHTTEXT
    SelectedIdle,      // COLOR_BTNFACE: a selected row while its list does not have the keyboard
    SelectedIdleText,  // COLOR_BTNTEXT
    HotRow,            // halfway from COLOR_WINDOW to COLOR_BTNFACE: the row under the mouse
    Accent,            // COLOR_HOTLIGHT: links and marks
    Band,              // COLOR_BTNFACE: the bands of headers
    Well,              // COLOR_WINDOW: the sunken wells under them
    Note,              // COLOR_INFOBK: tips and notes
    NoteText,          // COLOR_INFOTEXT
    Menu,              // COLOR_MENU
    Count
};

// the edges DrawEdge drew
enum class Edge {
    Pressed,  // BDR_SUNKENOUTER around: a flat button held down or turned on
    Raised,   // BDR_RAISEDINNER around: a caption bar
    Etched,   // EDGE_ETCHED around: a header band
    Rule,     // EDGE_ETCHED along the top: a dividing line
    Sunken,   // EDGE_SUNKEN around: a well
};

// the look the windows are drawn in
Look Current();
COLORREF Color(Role role);
// a brush of `role`'s color, owned here: never deleted by the caller, and good until the next Refresh()
HBRUSH Brush(Role role);
// a window class's background of `role`'s color, which follows changes of the colors by itself
HBRUSH ClassBackground(Role role);
// the edge `kind` drawn around (or along) `rect`
void Frame(HDC dc, const RECT& rect, Edge kind);
// the colors read again after the system's changed (WM_SYSCOLORCHANGE, WM_SETTINGCHANGE); every window of the
// thread is drawn again when they differ
void Refresh();

}  // namespace look
