// The rules of the look that need no window (look.h): the colors of Windows 11 light and dark and how they are mixed. Kept
// apart from look.cpp so the small test exe (tests/look_test.cpp) checks them without the app.
#pragma once

#include <windows.h>

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>

namespace look {

// `a` mixed with `b`, `weight` of 255 parts `b`
inline COLORREF Mix(COLORREF a, COLORREF b, int weight) {
    auto channel = [&](int shift) {
        int x = static_cast<int>((a >> shift) & 0xFF), y = static_cast<int>((b >> shift) & 0xFF);
        return static_cast<COLORREF>((x * (255 - weight) + y * weight + 127) / 255) << shift;
    };
    return channel(0) | channel(8) | channel(16);
}

// Windows 11's light colors, as its own apps draw them (WinUI's light theme over GDI's opaque panes)
namespace light {
constexpr COLORREF kWindow = RGB(0xFF, 0xFF, 0xFF);
constexpr COLORREF kText = RGB(0x1A, 0x1A, 0x1A);
constexpr COLORREF kGrayText = RGB(0x5F, 0x5F, 0x5F);
constexpr COLORREF kLine = RGB(0xE0, 0xE0, 0xE0);
constexpr COLORREF kDivider = RGB(0xEE, 0xEE, 0xEE);
constexpr COLORREF kHotRow = RGB(0xF5, 0xF5, 0xF5);
constexpr COLORREF kSelectedIdle = RGB(0xEB, 0xEB, 0xEB);
constexpr COLORREF kMenu = RGB(0xF9, 0xF9, 0xF9);
// the accent when Windows names none: Windows 11's default blue, and its darker step that links are drawn in
constexpr COLORREF kAccent = RGB(0x00, 0x78, 0xD4);
constexpr COLORREF kAccentDark = RGB(0x00, 0x5F, 0xB8);
}  // namespace light

// Windows 11's dark colors, as File Explorer, Notepad and Settings draw them in dark mode. The window is the dark
// background of the documents (pe-html dark.rs), so a message's body and the card around it are one surface
namespace dark {
constexpr COLORREF kWindow = RGB(0x1E, 0x1F, 0x22);
constexpr COLORREF kFace = RGB(0x20, 0x20, 0x20);
constexpr COLORREF kText = RGB(0xFF, 0xFF, 0xFF);
constexpr COLORREF kGrayText = RGB(0xAD, 0xAD, 0xAD);
constexpr COLORREF kLine = RGB(0x3D, 0x3D, 0x3D);
constexpr COLORREF kDivider = RGB(0x2C, 0x2C, 0x2C);
constexpr COLORREF kHotRow = RGB(0x2D, 0x2D, 0x2D);
constexpr COLORREF kSelectedIdle = RGB(0x38, 0x38, 0x38);
constexpr COLORREF kMenu = RGB(0x2B, 0x2B, 0x2B);
// a tab strip's pane, a layer over the face as Settings' cards
constexpr COLORREF kPane = RGB(0x2B, 0x2B, 0x2B);
// the circle of a sender's initials: lifted off the window
constexpr COLORREF kInitials = RGB(0x3A, 0x3A, 0x3A);
// a text field, as WinUI's dark text boxes: a step over the face
constexpr COLORREF kField = RGB(0x2D, 0x2D, 0x2D);
// the accent's lighter step when Windows names none (Windows' blue), the color links are drawn in
constexpr COLORREF kAccentLight = RGB(0x4C, 0xC2, 0xFF);
}  // namespace dark

// words that say something went wrong: Windows' red, lightened in dark (WinUI's critical colors)
constexpr COLORREF kErrorLight = RGB(0xC0, 0x00, 0x00);
constexpr COLORREF kErrorDark = RGB(0xFF, 0x99, 0xA4);

// a selected row: the accent faded to a tint, under the ordinary text
inline COLORREF SelectionTint(COLORREF accent) {
    return Mix(accent, light::kWindow, 204);
}

// a note's band (the information bars): the accent faded further
inline COLORREF NoteTint(COLORREF accent) {
    return Mix(accent, light::kWindow, 232);
}

// the same in dark: the accent faded toward the dark window, under the light text
inline COLORREF DarkSelectionTint(COLORREF accent) {
    return Mix(accent, dark::kWindow, 190);
}

inline COLORREF DarkNoteTint(COLORREF accent) {
    return Mix(accent, dark::kWindow, 220);
}

// the relative luminance of a color (WCAG 2), 0 to 1
inline double Luminance(COLORREF color) {
    auto linear = [](int value) {
        double c = value / 255.0;
        return c <= 0.03928 ? c / 12.92 : std::pow((c + 0.055) / 1.055, 2.4);
    };
    return 0.2126 * linear(GetRValue(color)) + 0.7152 * linear(GetGValue(color)) + 0.0722 * linear(GetBValue(color));
}

// the contrast of two colors (WCAG 2), 1 to 21
inline double Contrast(COLORREF a, COLORREF b) {
    double x = Luminance(a), y = Luminance(b);
    return (std::max(x, y) + 0.05) / (std::min(x, y) + 0.05);
}

// the color of links in light: the darker step of the user's accent while it reads on the window (4.5 to 1),
// else Windows' own blue
inline COLORREF LinkColor(COLORREF accentDark) {
    return Contrast(accentDark, light::kWindow) >= 4.5 ? accentDark : light::kAccentDark;
}

// the color of links in dark: the lighter step of the user's accent while it reads on the dark window, else the
// lighter step of Windows' blue
inline COLORREF DarkLinkColor(COLORREF accentLight) {
    return Contrast(accentLight, dark::kWindow) >= 4.5 ? accentLight : dark::kAccentLight;
}

// the Message Inspector's colours, in the order of look::Role from KindText: text, image, audio and video,
// application, message, multipart and other parts, then Wire's strings and numbers. Each reads on the window and on a
// selected row of its mode (look_test)
namespace kinds {
constexpr std::array<COLORREF, 8> kLight = {
    RGB(0x0b, 0x5c, 0xb8), RGB(0x74, 0x37, 0xc8), RGB(0x08, 0x6a, 0x70), RGB(0x9c, 0x3e, 0x00),
    RGB(0x1a, 0x6c, 0x33), RGB(0x55, 0x5e, 0x6a), RGB(0x9e, 0x12, 0x12), RGB(0x08, 0x6c, 0x48),
};
constexpr std::array<COLORREF, 8> kDark = {
    RGB(0x7a, 0xb8, 0xff), RGB(0xc5, 0x9b, 0xff), RGB(0x4f, 0xd1, 0xd9), RGB(0xff, 0xa8, 0x67),
    RGB(0x5f, 0xd4, 0x83), RGB(0xa6, 0xaf, 0xba), RGB(0xf0, 0xa8, 0x8a), RGB(0xa8, 0xd8, 0x9a),
};
}  // namespace kinds

// the taskbar's unread badge: a red rounded square filling the icon, the count white on it
namespace badge {
constexpr uint32_t kRedR = 0xC4, kRedG = 0x2B, kRedB = 0x1C;

// the corner's radius at an icon of `size` pixels: 2 at 16 (100 percent), as the DPI scales it
inline double Radius(int size) {
    return size / 8.0;
}

// how much of pixel (x, y) the square of `size` with corners of `radius` covers, 0 to 255: 4 by 4 samples, so its
// corners are smooth rather than stepped
inline int Coverage(int size, double radius, int x, int y) {
    int inside = 0;
    for (int sy = 0; sy < 4; sy++) {
        for (int sx = 0; sx < 4; sx++) {
            double px = x + (sx + 0.5) / 4, py = y + (sy + 0.5) / 4;
            // the distance past the corner's circle: only in the corners' squares
            double cx = std::clamp(px, radius, size - radius), cy = std::clamp(py, radius, size - radius);
            double dx = px - cx, dy = py - cy;
            inside += dx * dx + dy * dy <= radius * radius ? 1 : 0;
        }
    }
    return (inside * 255 + 8) / 16;
}

// a pixel of the badge, premultiplied BGRA as a 32-bit icon wants: white over the red by `text` (the number's
// coverage, 0 to 255), the whole by `shape`
inline uint32_t Pixel(int shape, int text) {
    uint32_t cover = static_cast<uint32_t>(shape), ink = static_cast<uint32_t>(text);
    auto channel = [&](uint32_t red) { return ((red * (255 - ink) + 255 * ink) / 255) * cover / 255; };
    uint32_t r = channel(kRedR), g = channel(kRedG), b = channel(kRedB);
    return (cover << 24) | (r << 16) | (g << 8) | b;
}
}  // namespace badge

}  // namespace look
