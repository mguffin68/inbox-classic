//! The Omarchy theme (docs/omarchy-pictures-plan.md, part C). Omarchy writes the current theme's colours to
//! `~/.local/state/omarchy/current/theme/colors.toml` and themes GTK only as light or dark Adwaita, so on Omarchy the
//! Linux app, with Appearance at System, takes the theme's colours itself: its windows (libadwaita's colour variables,
//! [`Theme::gtk_css`]) and, in dark mode, the dark look of the messages and the core's other pages
//! ([`Theme::documents`], `pe_html::set_dark_tones`).
//!
//! The file is the user's, but it is read as untrusted all the same: at most [`MAX_BYTES`], parsed as TOML, every
//! colour taken only as `#rrggbb`. Older themes name their colours `color0`..`color15` (and `selection_background`)
//! instead of the names of today; they are read the way Omarchy's own `omarchy-theme-color` reads them. What a theme
//! leaves out is mixed from what it has.

use std::path::{Path, PathBuf};

/// The largest `colors.toml` read
pub const MAX_BYTES: u64 = 256 * 1024;

/// An sRGB colour
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub [u8; 3]);

impl Color {
    /// `#rrggbb` (or `rrggbb`); None for anything else
    pub fn parse(text: &str) -> Option<Color> {
        let hex = text.trim().trim_start_matches('#');
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let byte = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
        Some(Color([byte(0)?, byte(2)?, byte(4)?]))
    }

    pub fn hex(self) -> String {
        let [r, g, b] = self.0;
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    /// This colour moved `amount` (0 to 1) of the way to `other`
    pub fn mix(self, other: Color, amount: f64) -> Color {
        let amount = amount.clamp(0.0, 1.0);
        let channel = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * amount).round() as u8;
        Color([
            channel(self.0[0], other.0[0]),
            channel(self.0[1], other.0[1]),
            channel(self.0[2], other.0[2]),
        ])
    }

    /// The relative luminance of WCAG 2
    pub fn luminance(self) -> f64 {
        let linear = |c: u8| {
            let c = c as f64 / 255.0;
            if c <= 0.039_28 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(self.0[0]) + 0.7152 * linear(self.0[1]) + 0.0722 * linear(self.0[2])
    }

    /// The contrast ratio of WCAG 2 between two colours, 1 to 21
    pub fn contrast(self, other: Color) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

const BLACK: Color = Color([0, 0, 0]);
const WHITE: Color = Color([255, 255, 255]);

/// `colour` mixed toward `toward` until it reads on `background` at `ratio`, at most all the way
fn readable(colour: Color, background: Color, toward: Color, ratio: f64) -> Color {
    let mut step = 0.0;
    let mut shown = colour;
    while shown.contrast(background) < ratio && step < 1.0 {
        step += 0.05;
        shown = colour.mix(toward, step);
    }
    shown
}

/// A theme's colours, every one there (read or mixed)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    pub dark: bool,
    pub background: Color,
    pub foreground: Color,
    pub accent: Color,
    pub selection: Color,
    pub red: Color,
    pub green: Color,
    pub yellow: Color,
}

impl Theme {
    /// The theme of the text of a `colors.toml`; None when it has no background or no foreground
    pub fn parse(text: &str) -> Option<Theme> {
        let table: toml::Table = text.parse().ok()?;
        let colour = |keys: &[&str]| {
            keys.iter()
                .find_map(|key| table.get(*key)?.as_str().and_then(Color::parse))
        };
        let background = colour(&["background", "color0"])?;
        let foreground = colour(&["foreground", "color7", "color15"])?;
        let mode = table
            .get("mode")
            .or_else(|| table.get("theme_type"))
            .and_then(|mode| mode.as_str())
            .map(str::to_ascii_lowercase);
        let dark = match mode.as_deref() {
            Some("light") => false,
            Some("dark") => true,
            _ => background.luminance() < 0.4,
        };
        let accent = colour(&["accent", "color4", "blue"]).unwrap_or(foreground);
        let selection =
            colour(&["selection", "selection_background", "color8"]).unwrap_or(background.mix(foreground, 0.2));
        Some(Theme {
            dark,
            background,
            foreground,
            accent,
            selection,
            red: colour(&["red", "color1"]).unwrap_or(Color([0xe0, 0x1b, 0x24])),
            green: colour(&["green", "color2"]).unwrap_or(Color([0x2e, 0xc2, 0x7e])),
            yellow: colour(&["yellow", "color3"]).unwrap_or(Color([0xe5, 0xa5, 0x0a])),
        })
    }

    /// The theme in the file at `path`, None when there is none or it can not be read as one
    pub fn read(path: &Path) -> Option<Theme> {
        let metadata = std::fs::metadata(path).ok()?;
        if !metadata.is_file() || metadata.len() > MAX_BYTES {
            return None;
        }
        Theme::parse(&std::fs::read_to_string(path).ok()?)
    }

    /// The window's background a little toward its text: `amount` 0 to 1
    fn tone(&self, amount: f64) -> Color {
        self.background.mix(self.foreground, amount)
    }

    /// The text on the accent's fill: the theme's background, or black or white, whichever reads better
    fn on_accent(&self) -> Color {
        [self.background, BLACK, WHITE]
            .into_iter()
            .max_by(|a, b| a.contrast(self.accent).total_cmp(&b.contrast(self.accent)))
            .unwrap_or(WHITE)
    }

    /// The accent as text and links on the background: readable (4.5:1), moved toward the text colour if need be
    fn accent_text(&self) -> Color {
        readable(self.accent, self.background, self.foreground, 4.5)
    }

    /// libadwaita's colour variables for this theme, a GTK style sheet (libadwaita 1.6 and newer)
    pub fn gtk_css(&self) -> String {
        let (bg, fg) = (self.background, self.foreground);
        // a light theme's lists and reading pane nearly white, as Adwaita's are: a message is shown on white, as it
        // was written, and so sits in the pane without a box around it
        let view = if self.dark { bg } else { bg.mix(WHITE, 0.85) };
        let side = if self.dark { self.tone(0.05) } else { self.tone(0.04) };
        let raised = if self.dark { self.tone(0.08) } else { bg.mix(WHITE, 0.6) };
        let popover = if self.dark { self.tone(0.06) } else { bg.mix(WHITE, 0.7) };
        let variables = [
            ("accent-bg-color", self.accent),
            ("accent-fg-color", self.on_accent()),
            ("accent-color", self.accent_text()),
            ("window-bg-color", bg),
            ("window-fg-color", fg),
            ("view-bg-color", view),
            ("view-fg-color", fg),
            ("headerbar-bg-color", side),
            ("headerbar-fg-color", fg),
            ("headerbar-backdrop-color", bg),
            ("sidebar-bg-color", side),
            ("sidebar-fg-color", fg),
            ("sidebar-backdrop-color", bg),
            ("secondary-sidebar-bg-color", side),
            ("secondary-sidebar-fg-color", fg),
            ("card-bg-color", raised),
            ("card-fg-color", fg),
            ("dialog-bg-color", popover),
            ("dialog-fg-color", fg),
            ("popover-bg-color", popover),
            ("popover-fg-color", fg),
            ("thumbnail-bg-color", raised),
            ("thumbnail-fg-color", fg),
            ("destructive-bg-color", self.red),
            ("destructive-fg-color", readable(WHITE, self.red, BLACK, 4.5)),
            ("destructive-color", readable(self.red, bg, fg, 4.5)),
            ("success-bg-color", self.green),
            ("success-fg-color", readable(WHITE, self.green, BLACK, 4.5)),
            ("success-color", readable(self.green, bg, fg, 4.5)),
            ("warning-bg-color", self.yellow),
            ("warning-fg-color", readable(BLACK, self.yellow, WHITE, 4.5)),
            ("warning-color", readable(self.yellow, bg, fg, 4.5)),
            ("error-bg-color", self.red),
            ("error-fg-color", readable(WHITE, self.red, BLACK, 4.5)),
            ("error-color", readable(self.red, bg, fg, 4.5)),
        ];
        let lines: String = variables
            .iter()
            .map(|(name, colour)| format!("--{name}:{};", colour.hex()))
            .collect();
        // the selected rows of lists: the theme's own selection colour, as its terminals and editors use it
        let selection = self.selection.hex();
        format!(
            ":root{{{lines}}}\
             .message-rows > row:selected, .navigation-sidebar > row:selected, list.rich-list > row:selected\
             {{background-color:{selection};}}"
        )
    }

    /// The tones of the core's dark documents (messages written on a dark background, the pages in place of a message,
    /// the app's cards, the editor, the help) in this theme; None for a light theme, whose windows show messages as
    /// they are
    pub fn documents(&self) -> Option<pe_html::DarkTones> {
        if !self.dark {
            return None;
        }
        let (bg, fg) = (self.background, self.foreground);
        Some(pe_html::DarkTones {
            background: bg.hex(),
            text: fg.hex(),
            secondary: readable(fg.mix(bg, 0.25), bg, fg, 4.5).hex(),
            link: self.accent_text().hex(),
            raised: self.tone(0.07).hex(),
            raised_more: self.tone(0.11).hex(),
            hover: self.tone(0.15).hex(),
            line: self.tone(0.2).hex(),
            line_strong: self.tone(0.3).hex(),
        })
    }
}

/// Where Omarchy keeps the current theme's colours: `$XDG_STATE_HOME`, or `~/.local/state`
pub fn colors_path() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local").join("state")))?;
    Some(state.join("omarchy").join("current").join("theme").join("colors.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATPPUCCIN: &str = "mode = \"dark\"\naccent = \"#89b4fa\"\nselection = \"#45475a\"\nbackground = \"#1e1e2e\"\n\
                              foreground = \"#cdd6f4\"\nred = \"#f38ba8\"\ngreen = \"#a6e3a1\"\nyellow = \"#f9e2af\"\n";
    const LATTE: &str = "mode = \"light\"\naccent = \"#1e66f5\"\nselection = \"#ccd0da\"\nbackground = \"#eff1f5\"\n\
                         foreground = \"#4c4f69\"\n";
    /// The format of older themes: ANSI colours, no mode
    const LEGACY: &str = "accent = \"#7aa2f7\"\nbackground = \"#1a1b26\"\nforeground = \"#a9b1d6\"\n\
                          selection_background = \"#7aa2f7\"\ncolor1 = \"#f7768e\"\ncolor2 = \"#9ece6a\"\n";

    #[test]
    fn themes_are_read() {
        let dark = Theme::parse(CATPPUCCIN).unwrap();
        assert!(dark.dark);
        assert_eq!(dark.accent.hex(), "#89b4fa");
        assert_eq!(dark.selection.hex(), "#45475a");
        let light = Theme::parse(LATTE).unwrap();
        assert!(!light.dark);
        // an older theme: its mode from its background, its red from color1
        let legacy = Theme::parse(LEGACY).unwrap();
        assert!(legacy.dark);
        assert_eq!(legacy.red.hex(), "#f7768e");
        assert_eq!(legacy.selection.hex(), "#7aa2f7");
        // a light background without a mode is light
        assert!(
            !Theme::parse("background = \"#fafafa\"\nforeground = \"#222222\"\n")
                .unwrap()
                .dark
        );
    }

    #[test]
    fn what_is_not_a_theme_is_none() {
        for text in [
            "",
            "background = \"#1e1e2e\"",
            "background = \"red\"\nforeground = \"#ffffff\"",
            "background = \"#1e1e2e;}*{color:red\"\nforeground = \"#ffffff\"",
            "not toml at all [[[",
        ] {
            assert_eq!(Theme::parse(text), None, "{text}");
        }
    }

    #[test]
    fn the_style_sheet_has_every_colour_and_nothing_else() {
        let css = Theme::parse(CATPPUCCIN).unwrap().gtk_css();
        assert!(css.starts_with(":root{--accent-bg-color:#89b4fa;"), "{css}");
        assert!(
            css.contains("--window-bg-color:#1e1e2e;--window-fg-color:#cdd6f4;"),
            "{css}"
        );
        assert!(css.contains("{background-color:#45475a;}"), "{css}");
        // only the hex of colours ever comes from the file
        let values: Vec<&str> = css
            .split(':')
            .skip(1)
            .map(|v| v.split([';', '}']).next().unwrap())
            .collect();
        assert!(
            values
                .iter()
                .filter(|v| v.starts_with('#'))
                .all(|v| Color::parse(v).is_some()),
            "{css}"
        );
    }

    #[test]
    fn text_on_the_accent_and_links_read() {
        for text in [CATPPUCCIN, LATTE, LEGACY] {
            let theme = Theme::parse(text).unwrap();
            assert!(theme.on_accent().contrast(theme.accent) >= 4.5, "{text}");
            assert!(theme.accent_text().contrast(theme.background) >= 4.5, "{text}");
        }
        // an accent too close to the background is moved toward the text for links
        let dim =
            Theme::parse("mode = \"dark\"\naccent = \"#303040\"\nbackground = \"#1e1e2e\"\nforeground = \"#cdd6f4\"")
                .unwrap();
        assert!(dim.accent_text().contrast(dim.background) >= 4.5);
    }

    #[test]
    fn documents_follow_only_a_dark_theme() {
        assert_eq!(Theme::parse(LATTE).unwrap().documents(), None);
        let tones = Theme::parse(CATPPUCCIN).unwrap().documents().unwrap();
        assert_eq!((tones.background.as_str(), tones.text.as_str()), ("#1e1e2e", "#cdd6f4"));
        let secondary = Color::parse(&tones.secondary).unwrap();
        assert!(secondary.contrast(Color::parse(&tones.background).unwrap()) >= 4.5);
    }

    #[test]
    fn a_file_too_large_is_not_read() {
        let dir = pe_testkit::TempDir::new("omarchy-theme");
        let path = dir.path().join("colors.toml");
        std::fs::write(&path, CATPPUCCIN).unwrap();
        assert!(Theme::read(&path).is_some());
        std::fs::write(&path, format!("{CATPPUCCIN}{}", "#".repeat(MAX_BYTES as usize))).unwrap();
        assert!(Theme::read(&path).is_none());
        assert!(Theme::read(&dir.path().join("missing.toml")).is_none());
    }
}
