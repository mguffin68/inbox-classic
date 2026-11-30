// The rules of the look that need no window (look.h): the colors of Windows 11 light and how they are mixed. Kept
// apart from look.cpp so the small test exe (tests/look_test.cpp) checks them without the app.
#pragma once

#include <windows.h>

#include <algorithm>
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

// a selected row: the accent faded to a tint, under the ordinary text
inline COLORREF SelectionTint(COLORREF accent) {
    return Mix(accent, light::kWindow, 204);
}

// a note's band (the information bars): the accent faded further
inline COLORREF NoteTint(COLORREF accent) {
    return Mix(accent, light::kWindow, 232);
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
