// The colors, edges and Windows 11 conventions of what the app draws itself, named by what they are for: every
// self-drawn part asks here instead of calling GetSysColor, GetSysColorBrush or DrawEdge itself, so that the look
// follows the appearance chosen in Options (or Windows' app mode) from look.cpp alone. The common controls are version
// 6 (app.manifest), themed as Windows 11 draws its own apps, dark ones through uxtheme's unnamed exports (look.cpp, behind a check of Windows'
// build); the parts the app draws match them.
#pragma once

#include <windows.h>

#include <commctrl.h>

#include "inbox_classic.h"
#include "lookrules.h"

namespace look {

// what a color is for (Windows 11's light and dark values in lookrules.h; the system's colors under high contrast)
enum class Role {
    Window,            // lists and the background of what they show
    Field,             // a text field on the face: the window's color in light, a step over the face in dark
    Text,              // the words on them
    Face,              // the window's face: dialogs, bars, buttons
    FaceText,          // the words on it
    GrayText,          // quiet words: dates, notes, labels of details
    Line,              // one-pixel frames and rules
    Divider,           // the hairline between the rows of a list
    Selected,          // a selected row while its list has the keyboard: the accent faded to a tint
    SelectedText,      // the words on it
    SelectedIdle,      // a selected row while its list does not have the keyboard
    SelectedIdleText,  // the words on it
    HotRow,            // the row under the mouse
    Accent,            // links and the marks of a selection
    Well,              // where a message's body lies
    Note,              // information bars and notes
    NoteText,          // the words on them
    NoteGrayText,      // quiet words on them (an account bar's last error)
    Menu,              // a menu's background, under its pictures
    ErrorText,         // words that say something went wrong
    Initials,          // the circle of a sender without a picture, under their initials in gray text
    // the security bar over a signed or encrypted message, in the tones of the labels of its parts (pe-html secure.rs):
    // the frame, the fill and the words of each
    VerifiedFrame,
    VerifiedFill,
    VerifiedText,
    GoodFrame,
    GoodFill,
    GoodText,
    WarningFrame,
    WarningFill,
    WarningText,
    NeutralFrame,
    NeutralFill,
    NeutralText,
    // the Message Inspector: each kind of part's colour (its media type, icon and size bar), readable on the window
    // (WCAG AA) in both modes, and Wire's strings and numbers
    KindText,
    KindImage,
    KindMedia,
    KindApplication,
    KindMessage,
    KindMultipart,
    CodeString,
    CodeNumber,
    Count
};

// the edges the self-drawn parts have
enum class Edge {
    Pressed,  // a flat button held down or turned on: a rounded tint
    Raised,   // a caption bar: a line under it
    Etched,   // a card: one line with rounded corners
    Rule,     // a dividing line along the top
    Sunken,   // a well: as a card
};

// the window thread's hooks set up, before any window (wWinMain): the windows it makes get look's subclasses (class
// backgrounds that follow the colors, flat client edges, group boxes as headings, etched lines, status bars, toolbars'
// hover, and in dark mode the controls' dark themes, the menu bar, check boxes, tabs and the colors of dialogs)
void Start();
// whether the app is drawn dark now: the appearance chosen (or, for the system's, Windows' app mode) is dark, high
// contrast is off and this Windows has the dark themes of the controls
bool Dark();
// Options > General > Appearance: the system's app mode, or always light or dark; set before Start and whenever it
// changes, when every window takes the colors of it (Refresh). High contrast still comes first.
void SetAppearance(PeAppearance appearance);
// called after the colors changed (Refresh), before every window is drawn again: what keeps pictures or documents in the
// colors of the moment (the icon strips, the web views)
void OnChange(void (*listener)());
COLORREF Color(Role role);
// the semibold of `font`, made once for each and owned here: never deleted by the caller
HFONT Semibold(HFONT font);
// a brush of `role`'s color, owned here: never deleted by the caller, and good until the next Refresh()
HBRUSH Brush(Role role);
// a window class's background of `role`'s color, which follows changes of the colors by itself
HBRUSH ClassBackground(Role role);
// the edge `kind` drawn around (or along) `rect`
void Frame(HDC dc, const RECT& rect, Edge kind);
// a flat push button the app draws itself (the chevron, Sorted by, a message's buttons): its face of `back`, a rounded
// tint under the mouse or pressed; the rectangle its content goes in
RECT FlatButton(const DRAWITEMSTRUCT& item, bool pressed, Role back = Role::Face);
// a button or link drawn again as the mouse comes onto it and leaves it, and whether the mouse is over it
void TrackHover(HWND control);
bool Hot(HWND control);
// the face of an owner-drawn push button, themed, hot under the mouse; `partner` the other part of a split button: the
// two drawn as one button, a line between them
void PushButtonFace(const DRAWITEMSTRUCT& item, bool pushed, HWND partner = nullptr);
// the colors read again after the system's changed (WM_SYSCOLORCHANGE, WM_SETTINGCHANGE: the app mode, the accent, high
// contrast); when they differ every window of the thread takes the controls' themes of the mode and is drawn again
void Refresh();

// what a top-level window is, for its frame: the title bar and the menu bar on the window's face, one surface with the
// command bar under them; small round corners of a popup
enum class WindowKind { Main, Dialog, Popup };
void DecorateWindow(HWND window, WindowKind kind);
// the folder tree as File Explorer's navigation pane (its theme, whole rows, no lines) and the lists double buffered,
// both without the dotted focus rectangle until the keyboard is used
void ThemeTree(HWND tree);
void ThemeList(HWND list);
// a row of a tree in custom draw, as File Explorer's navigation pane draws it: the selected and the hot row a rounded
// tint (not the theme's bordered box), its words on it. ITEMPREPAINT: true when the row is selected, which then wants
// NavigationMarker at ITEMPOSTPAINT: the short accent bar at its left
bool NavigationRow(NMTVCUSTOMDRAW* draw);
void NavigationMarker(const NMTVCUSTOMDRAW* draw);
// a window's flat edge with round corners, as Windows 11's search boxes
void RoundEdge(HWND window);
// what is drawn in the square `box` cut to a circle, smoothly, `outside` around it: a sender's picture as Windows 11's
// (and the Mac's and Linux's) contacts show it
void CircleOff(HDC dc, const RECT& box, COLORREF outside);
// the brush of a tab strip's pane as the theme draws it (Windows 11: a near white; a layer over the face in dark), for
// the controls that lie on it
HBRUSH TabPaneBrush();

}  // namespace look
