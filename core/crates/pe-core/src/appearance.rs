//! The app's appearance, the same choice in the three apps: the system's light or dark mode, or one of the two
//! whatever the system uses. Each app applies it its own way (Windows' own palette and uxtheme's app mode, the Mac's
//! `NSApp.appearance`, libadwaita's color scheme) and keeps it as the app preference `appearance`, its number below.

use pe_i18n::{Text, tr};

/// What the user chose in Settings > General > Appearance
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Appearance {
    /// Light or dark as the system is, following it as it changes
    #[default]
    System = 0,
    Light = 1,
    Dark = 2,
}

/// The three, in the order the settings list them and of their numbers
pub const ALL: [Appearance; 3] = [Appearance::System, Appearance::Light, Appearance::Dark];

impl Appearance {
    /// The choice kept as `number`, System for anything else
    pub fn from_number(number: u32) -> Self {
        ALL.get(number as usize).copied().unwrap_or_default()
    }

    /// Its number, as the preference keeps it
    pub fn number(self) -> u32 {
        self as u32
    }

    /// Whether the app is drawn dark with this choice when the system's mode is `system_dark`
    pub fn dark(self, system_dark: bool) -> bool {
        match self {
            Appearance::System => system_dark,
            Appearance::Light => false,
            Appearance::Dark => true,
        }
    }

    /// Its name in the settings' list
    pub fn name(self) -> String {
        tr(match self {
            Appearance::System => Text::UiAppearanceSystem,
            Appearance::Light => Text::UiAppearanceLight,
            Appearance::Dark => Text::UiAppearanceDark,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_round_trip_and_unknown_is_system() {
        for appearance in ALL {
            assert_eq!(Appearance::from_number(appearance.number()), appearance);
        }
        assert_eq!(Appearance::from_number(3), Appearance::System);
        assert_eq!(Appearance::from_number(u32::MAX), Appearance::System);
    }

    #[test]
    fn system_follows_and_the_others_do_not() {
        assert!(Appearance::System.dark(true));
        assert!(!Appearance::System.dark(false));
        assert!(!Appearance::Light.dark(true));
        assert!(Appearance::Dark.dark(false));
    }

    #[test]
    fn names_come_from_the_catalog() {
        assert_eq!(Appearance::System.name(), tr(Text::UiAppearanceSystem));
        assert_eq!(Appearance::Light.name(), tr(Text::UiAppearanceLight));
        assert_eq!(Appearance::Dark.name(), tr(Text::UiAppearanceDark));
        assert_ne!(Appearance::Light.name(), Appearance::Dark.name());
    }
}
