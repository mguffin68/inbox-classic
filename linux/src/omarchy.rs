//! The Omarchy theme (docs/omarchy-pictures-plan.md, part C): on Omarchy, with Preferences > Appearance at the
//! system's, the windows take the colours of the desktop's theme and, in dark mode, so do the messages shown on a dark
//! background. Omarchy writes the theme to `~/.local/state/omarchy/current/theme/colors.toml` (the core reads it,
//! `pe_core::omarchy`) and swaps it when the user picks another theme; the file is looked at every
//! [`LOOK_EVERY`], so a switch shows within moments. Light and Dark in Preferences are plain Adwaita, as on any desktop.

use std::cell::RefCell;
use std::time::{Duration, SystemTime};

use gtk::{gdk, glib};

use pe_core::appearance::Appearance;
use pe_core::omarchy::Theme;

/// How often the theme's file is looked at: a metadata read, nothing more unless it changed
const LOOK_EVERY: Duration = Duration::from_secs(2);

#[derive(Default)]
struct State {
    /// The file as last seen (its time and size), to read it again only when it changed
    seen: Option<(SystemTime, u64)>,
    /// The theme of the file, when there is one
    theme: Option<Theme>,
    /// The style sheet of the theme's colours, on the display while it is followed
    provider: Option<gtk::CssProvider>,
    /// The theme followed now: the windows and the documents in its colours
    followed: Option<Theme>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

/// Starts looking at the theme's file (once, at the start)
pub fn watch() {
    look();
    glib::timeout_add_local(LOOK_EVERY, || {
        look();
        glib::ControlFlow::Continue
    });
}

#[cfg(feature = "e2e")]
thread_local! {
    /// The UI test's theme file, in place of Omarchy's
    static TEST_PATH: RefCell<Option<std::path::PathBuf>> = const { RefCell::new(None) };
}

/// The UI test's theme file in place of Omarchy's (None: Omarchy's again)
#[cfg(feature = "e2e")]
pub fn use_test_path(path: Option<std::path::PathBuf>) {
    TEST_PATH.with(|test| *test.borrow_mut() = path);
}

/// Where the theme's colours are
fn colors_path() -> Option<std::path::PathBuf> {
    #[cfg(feature = "e2e")]
    if let Some(path) = TEST_PATH.with(|path| path.borrow().clone()) {
        return Some(path);
    }
    pe_core::omarchy::colors_path()
}

/// The file read again when it changed (or came, or went), and the theme followed or let go as it says
fn look() {
    let path = colors_path();
    let seen = path
        .as_deref()
        .and_then(|path| std::fs::metadata(path).ok())
        .map(|metadata| (metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH), metadata.len()));
    let changed = STATE.with(|state| {
        let mut state = state.borrow_mut();
        if state.seen == seen && (seen.is_some() || state.theme.is_none()) {
            return false;
        }
        state.seen = seen;
        state.theme = path.as_deref().and_then(Theme::read);
        true
    });
    if changed {
        apply(crate::settings::appearance(&crate::settings::Settings::load()));
    }
}

/// The windows drawn in `appearance`: with System, the Omarchy theme's colours when there is one, else the system's
/// style; Light and Dark as libadwaita draws them
pub fn apply(appearance: Appearance) {
    let theme = match appearance {
        Appearance::System => STATE.with(|state| state.borrow().theme.clone()),
        Appearance::Light | Appearance::Dark => None,
    };
    adw::StyleManager::default().set_color_scheme(match (appearance, &theme) {
        (Appearance::System, Some(theme)) if theme.dark => adw::ColorScheme::ForceDark,
        (Appearance::System, Some(_)) => adw::ColorScheme::ForceLight,
        (Appearance::System, None) => adw::ColorScheme::Default,
        (Appearance::Light, _) => adw::ColorScheme::ForceLight,
        (Appearance::Dark, _) => adw::ColorScheme::ForceDark,
    });
    let before = STATE.with(|state| {
        let mut state = state.borrow_mut();
        if let (Some(provider), Some(display)) = (state.provider.take(), gdk::Display::default()) {
            gtk::style_context_remove_provider_for_display(&display, &provider);
        }
        if let (Some(theme), Some(display)) = (&theme, gdk::Display::default()) {
            let provider = gtk::CssProvider::new();
            provider.load_from_string(&theme.gtk_css());
            // above the app's own style sheet, which names libadwaita's colours and so takes these
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
            );
            state.provider = Some(provider);
        }
        std::mem::replace(&mut state.followed, theme.clone())
    });
    let tones = theme.as_ref().and_then(Theme::documents);
    if before.as_ref().and_then(Theme::documents) != tones {
        pe_html::set_dark_tones(tones);
        documents_changed();
    }
}

/// The background of a dark message in the theme followed, None for the core's own
pub fn dark_background() -> Option<String> {
    STATE.with(|state| {
        let state = state.borrow();
        let tones = state.followed.as_ref()?.documents()?;
        Some(tones.background)
    })
}

/// The theme followed now, for the UI test
#[cfg(feature = "e2e")]
pub fn followed() -> Option<Theme> {
    STATE.with(|state| state.borrow().followed.clone())
}

/// The messages shown made again in the documents' new tones (once the app runs: at the start nothing is shown)
fn documents_changed() {
    if !crate::app::started() {
        return;
    }
    crate::webview::update_backgrounds();
    crate::preferences::reload_messages();
}
