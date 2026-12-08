// The rules of the look (src/lookrules.h): Windows 11 light's and dark's colors read on each other. Built with the app and run by
// scripts/win-build.cmd; prints each failure and exits with 1 when there is one.
#include "lookrules.h"

#include <cstdio>

namespace {

int g_failures = 0;

void Check(bool ok, const char* what) {
    if (!ok) {
        std::printf("FAILED: %s\n", what);
        g_failures++;
    }
}

void Colors() {
    using namespace look;
    // text and gray text read on the window and on the faces (WCAG AA, 4.5 to 1)
    Check(Contrast(light::kText, light::kWindow) >= 7, "text on the window");
    Check(Contrast(light::kGrayText, light::kWindow) >= 4.5, "gray text on the window");
    Check(Contrast(light::kGrayText, RGB(0xF0, 0xF0, 0xF0)) >= 4.5, "gray text on the face");
    // a selected row is a tint of the accent the text reads on, and differs from the hot row and the idle selection
    COLORREF tint = SelectionTint(light::kAccent);
    Check(Contrast(light::kText, tint) >= 7, "text on a selected row");
    Check(tint != light::kHotRow && tint != light::kSelectedIdle, "selection, hot row and idle selection differ");
    Check(Contrast(light::kText, NoteTint(light::kAccent)) >= 7, "text on a note");
    // gray words on a note too (an account bar's last error): AA
    Check(Contrast(light::kGrayText, NoteTint(light::kAccent)) >= 4.5, "gray text on a note");
    // links: the accent's darker step while it reads, Windows' blue when it does not (a yellow accent)
    Check(LinkColor(light::kAccentDark) == light::kAccentDark, "Windows' blue is a link color");
    Check(Contrast(LinkColor(RGB(0xFF, 0xD7, 0x00)), light::kWindow) >= 4.5, "a light accent's links still read");
    Check(LinkColor(RGB(0x8E, 0x00, 0x38)) == RGB(0x8E, 0x00, 0x38), "a dark accent is the link color");
    // the lines are visible on the window, and lighter than gray text
    Check(light::kLine != light::kWindow && Luminance(light::kLine) > Luminance(light::kGrayText), "lines are light");
    // the inspector's kinds and Wire's tokens read on the window and on a selected row, in both modes
    for (COLORREF kind : kinds::kLight) {
        Check(Contrast(kind, light::kWindow) >= 4.5, "an inspector colour on the window");
        Check(Contrast(kind, SelectionTint(light::kAccent)) >= 4.5, "an inspector colour on a selected row");
    }
    for (COLORREF kind : kinds::kDark) {
        Check(Contrast(kind, dark::kWindow) >= 4.5, "an inspector colour on the dark window");
        Check(Contrast(kind, DarkSelectionTint(light::kAccent)) >= 4.5, "an inspector colour on a dark selected row");
    }
    // the mixing ends
    Check(Mix(RGB(0, 0, 0), RGB(255, 255, 255), 0) == RGB(0, 0, 0), "a mix of nothing");
    Check(Mix(RGB(0, 0, 0), RGB(255, 255, 255), 255) == RGB(255, 255, 255), "a mix of all");
}

// dark mode: the same rules on the dark colors
void DarkColors() {
    using namespace look;
    Check(Contrast(dark::kText, dark::kWindow) >= 7, "dark: text on the window");
    Check(Contrast(dark::kText, dark::kFace) >= 7, "dark: text on the face");
    Check(Contrast(dark::kGrayText, dark::kWindow) >= 4.5, "dark: gray text on the window");
    Check(Contrast(dark::kGrayText, dark::kPane) >= 4.5, "dark: gray text on a tab's pane");
    Check(Contrast(dark::kGrayText, dark::kField) >= 4.5, "dark: gray text in a field");
    Check(Luminance(dark::kField) > Luminance(dark::kFace), "dark: a field stands out of the face");
    Check(Contrast(dark::kGrayText, dark::kInitials) >= 4.5, "dark: initials on their circle");
    Check(Luminance(dark::kInitials) > Luminance(dark::kHotRow), "dark: the circle of initials shows on a hot row");
    Check(Contrast(dark::kGrayText, dark::kSelectedIdle) >= 4.5, "dark: gray text on an idle selection");
    COLORREF tint = DarkSelectionTint(light::kAccent);
    Check(Contrast(dark::kText, tint) >= 7, "dark: text on a selected row");
    Check(Contrast(dark::kGrayText, tint) >= 4.5, "dark: gray text on a selected row");
    Check(tint != dark::kHotRow && tint != dark::kSelectedIdle && tint != dark::kWindow, "dark: selection, hot row and idle selection differ");
    Check(Contrast(dark::kGrayText, DarkNoteTint(light::kAccent)) >= 4.5, "dark: gray text on a note");
    // links: the accent's lighter step while it reads, Windows' light blue when it does not (a dark accent)
    Check(DarkLinkColor(dark::kAccentLight) == dark::kAccentLight, "dark: Windows' light blue is a link color");
    Check(Contrast(DarkLinkColor(RGB(0x30, 0x10, 0x60)), dark::kWindow) >= 4.5, "dark: a dark accent's links still read");
    // lines show on the window, the hot row and the selection differ from it
    Check(Luminance(dark::kLine) > Luminance(dark::kWindow) && Luminance(dark::kLine) < Luminance(dark::kGrayText), "dark: lines between window and gray text");
    Check(Luminance(dark::kHotRow) > Luminance(dark::kWindow), "dark: the hot row lifts off the window");
    // the error words read on both faces
    Check(Contrast(kErrorLight, RGB(0xF0, 0xF0, 0xF0)) >= 4.5, "error words on the light face");
    Check(Contrast(kErrorDark, dark::kFace) >= 4.5, "error words on the dark face");
}

// the taskbar badge: a smooth rounded square, filled to its edges, premultiplied
void Badge() {
    using namespace look;
    for (int size : {16, 20, 24, 32}) {
        double radius = badge::Radius(size);
        Check(badge::Coverage(size, radius, size / 2, size / 2) == 255, "the badge's middle is solid");
        Check(badge::Coverage(size, radius, size / 2, 0) == 255 && badge::Coverage(size, radius, 0, size / 2) == 255,
              "the badge fills the icon to its edges");
        // along the top edge from the corner: rising through partly covered pixels to solid, not one step
        int partly = 0;
        for (int x = 0; x <= static_cast<int>(radius); x++) {
            int edge = badge::Coverage(size, radius, x, 0);
            partly += edge > 0 && edge < 255 ? 1 : 0;
            Check(edge == badge::Coverage(size, radius, size - 1 - x, size - 1) && edge == badge::Coverage(size, radius, 0, x),
                  "the four corners are alike");
        }
        Check(badge::Coverage(size, radius, 0, 0) < 255, "the corner is rounded");
        Check(partly > 0, "the corner's arc is partly covered, not stepped");
    }
    Check(badge::Radius(16) == 2, "2 pixels of radius at 100 percent");
    Check(badge::Pixel(255, 0) == (0xFF000000u | (badge::kRedR << 16) | (badge::kRedG << 8) | badge::kRedB),
          "a solid pixel without text is the red");
    Check(badge::Pixel(255, 255) == 0xFFFFFFFFu, "under the number it is white");
    uint32_t half = badge::Pixel(128, 255);
    Check((half >> 24) == 128 && ((half >> 16) & 0xFF) <= 128, "a partly covered pixel is premultiplied");
    Check(badge::Pixel(0, 255) == 0, "outside it is clear");
}

}  // namespace

int main() {
    Colors();
    DarkColors();
    Badge();
    if (g_failures == 0) {
        std::printf("look tests passed\n");
    }
    return g_failures == 0 ? 0 : 1;
}
