//! Omarchy's mail keys (docs/omarchy-pictures-plan.md, part D). Omarchy 4 binds Super+Shift+E ("Email") and
//! Super+Shift+Alt+E ("New email") to HEY's web app; the user's own `~/.config/hypr/bindings.lua` can give them to
//! another program with `o.rebind`. Once Inbox Classic is the default mail app, it offers to take them, and
//! Preferences turns them on or off: one marked block at the end of that file ([`BEGIN`] to [`END`]), which taking
//! them off removes again, leaving the file byte for byte as it was.
//!
//! The text is changed by pure functions ([`with_keys`], [`without_keys`], [`state`]); the file is written only when
//! it is a regular file (a link is followed to its file, which is written in place, so the link stays), a backup of
//! the first version beside it, the new text through a temporary file in the same folder and a rename. Hyprland reads
//! its configuration again by itself; `hyprctl reload` asks it to at once.

use std::path::{Path, PathBuf};

/// The first line of the block (after the newline that starts it)
pub const BEGIN: &str = "-- Inbox Classic: begin (Preferences in Inbox Classic can remove this block)";
/// Its last line
pub const END: &str = "-- Inbox Classic: end";

/// The keys the block takes, as Omarchy's bindings write them
const KEYS: [&str; 2] = ["SUPER + SHIFT + E", "SUPER + SHIFT + ALT + E"];

/// The block: the two keys rebound to the app (its window brought forward when it runs) and a new message
fn block() -> String {
    format!(
        "\n{BEGIN}\n\
         o.rebind(\"SUPER + SHIFT + E\", \"Email\", {{ launch = \"inbox-classic\", focus = \"^com\\\\.inboxclassic\\\\.InboxClassic$\" }})\n\
         o.rebind(\"SUPER + SHIFT + ALT + E\", \"New email\", {{ launch = \"inbox-classic mailto:\" }})\n\
         {END}\n"
    )
}

/// What the file says of the keys
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeysState {
    /// The block is there: the keys open Inbox Classic
    Ours,
    /// Not there, the keys free to take
    Free,
    /// Not there, and the user's own lines bind or unbind one of the keys: left as they are
    Taken,
}

/// Where the block starts and ends in `text` (from its first newline to after its last), when it is there
fn block_range(text: &str) -> Option<(usize, usize)> {
    let begin = text.find(&format!("\n{BEGIN}\n"))?;
    let end_line = text[begin..].find(&format!("\n{END}\n"))? + begin;
    Some((begin, end_line + END.len() + 2))
}

/// Whether a line of the user's own binds, rebinds or unbinds one of the keys (a comment does not)
fn names_a_key(line: &str) -> bool {
    let code = line.split("--").next().unwrap_or_default();
    let normalized: String = code
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_uppercase();
    KEYS.iter().any(|key| {
        let quoted = [format!("\"{key}\""), format!("'{key}'")];
        quoted.iter().any(|key| normalized.contains(key.as_str()))
    })
}

/// What `text` (the file's) says of the keys
pub fn state(text: &str) -> KeysState {
    if block_range(text).is_some() {
        return KeysState::Ours;
    }
    if text.lines().any(names_a_key) {
        return KeysState::Taken;
    }
    KeysState::Free
}

/// `text` with the block at its end; None when the user's own lines name the keys
pub fn with_keys(text: &str) -> Option<String> {
    match state(text) {
        KeysState::Ours => Some(text.to_string()),
        KeysState::Taken => None,
        KeysState::Free => Some(format!("{text}{}", block())),
    }
}

/// `text` without the block, as it was before it was added
pub fn without_keys(text: &str) -> String {
    match block_range(text) {
        Some((begin, end)) => format!("{}{}", &text[..begin], &text[end..]),
        None => text.to_string(),
    }
}

/// The user's Hyprland key bindings of Omarchy 4: `$XDG_CONFIG_HOME/hypr/bindings.lua` (or `~/.config`), when it is
/// there and this is Omarchy (its files in `~/.local/share/omarchy`, or `OMARCHY_PATH`)
pub fn bindings_path() -> Option<PathBuf> {
    #[cfg(feature = "e2e")]
    if let Some(path) = TEST_PATH.with(|path| path.borrow().clone()) {
        return Some(path);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let omarchy = std::env::var_os("OMARCHY_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local").join("share").join("omarchy"));
    if !omarchy.is_dir() {
        return None;
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    let path = config.join("hypr").join("bindings.lua");
    path.is_file().then_some(path)
}

#[cfg(feature = "e2e")]
thread_local! {
    /// The UI test's bindings file, in place of the user's
    static TEST_PATH: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// The UI test's bindings file in place of the user's (None: the user's again)
#[cfg(feature = "e2e")]
pub fn use_test_path(path: Option<PathBuf>) {
    TEST_PATH.with(|test| *test.borrow_mut() = path);
}

/// What the user's bindings say of the keys now; None off Omarchy 4 (or when the file can not be read)
pub fn current() -> Option<KeysState> {
    let path = bindings_path()?;
    Some(state(&std::fs::read_to_string(path).ok()?))
}

/// Gives the keys to Inbox Classic (`on`) or back to what Omarchy and the user's own lines say. An error says why the
/// file was not changed
pub fn set(on: bool) -> std::io::Result<()> {
    let path = bindings_path().ok_or_else(|| std::io::Error::other("no Omarchy key bindings"))?;
    // a link is followed: its file is written in place, so the link stays as the user made it
    let file = std::fs::canonicalize(&path)?;
    if !std::fs::metadata(&file)?.is_file() {
        return Err(std::io::Error::other("not a regular file"));
    }
    let text = std::fs::read_to_string(&file)?;
    let changed = if on {
        with_keys(&text).ok_or_else(|| std::io::Error::other("the keys are bound by the user's own lines"))?
    } else {
        without_keys(&text)
    };
    if changed == text {
        return Ok(());
    }
    write_beside(&file, &text, &changed)?;
    // Hyprland reads the file again by itself; asked to now, where hyprctl is there
    let _ = std::process::Command::new("hyprctl")
        .arg("reload")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    Ok(())
}

/// `changed` written over `file` (whose text was `before`) through a temporary file in its folder, the first version
/// kept beside it as `<name>.inbox-classic-backup`
fn write_beside(file: &Path, before: &str, changed: &str) -> std::io::Result<()> {
    let dir = file.parent().ok_or_else(|| std::io::Error::other("no folder"))?;
    let name = file
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| std::io::Error::other("no name"))?;
    let backup = dir.join(format!("{name}.inbox-classic-backup"));
    if !backup.exists() {
        std::fs::write(&backup, before)?;
    }
    let temporary = dir.join(format!(".{name}.inbox-classic-{}", std::process::id()));
    let permissions = std::fs::metadata(file)?.permissions();
    std::fs::write(&temporary, changed)?;
    std::fs::set_permissions(&temporary, permissions)?;
    std::fs::rename(&temporary, file).inspect_err(|_| {
        let _ = std::fs::remove_file(&temporary);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Omarchy 4's own bindings.lua as it comes
    const OMARCHY: &str = "-- Keep only your personal keybinding overrides here. Add new bindings with\n\
                           -- o.bind or replace defaults with o.rebind.\n\
                           -- o.rebind(\"SUPER + SHIFT + F\", \"File manager\", { launch = \"flea\" })\n\
                           -- o.bind(\"SUPER + PERIOD\", nil, { panel = \"omarchy.emojis\" })\n";

    #[test]
    fn the_keys_are_taken_and_given_back_byte_for_byte() {
        for text in [OMARCHY, "", "o.bind(\"SUPER + SHIFT + R\", \"SSH\", \"ssh x\")", "\n\n"] {
            assert_eq!(state(text), KeysState::Free, "{text:?}");
            let with = with_keys(text).unwrap();
            assert!(with.starts_with(text));
            assert_eq!(state(&with), KeysState::Ours);
            assert!(with.contains("o.rebind(\"SUPER + SHIFT + E\", \"Email\""), "{with}");
            assert!(with.contains("{ launch = \"inbox-classic mailto:\" }"), "{with}");
            // asked twice, one block
            assert_eq!(with_keys(&with).unwrap(), with);
            assert_eq!(without_keys(&with), text, "{with:?}");
        }
        // lines the user added after the block stay when it goes
        let with = with_keys(OMARCHY).unwrap();
        let later = format!("{with}o.bind(\"SUPER + J\", nil, \"j\")\n");
        assert_eq!(
            without_keys(&later),
            format!("{OMARCHY}o.bind(\"SUPER + J\", nil, \"j\")\n")
        );
    }

    #[test]
    fn the_users_own_lines_for_the_keys_are_left_alone() {
        for line in [
            "o.rebind(\"SUPER + SHIFT + E\", \"Email\", { launch = \"thunderbird\" })",
            "o.bind('SUPER + SHIFT + ALT + E', nil, 'x')",
            "hl.unbind(\"SUPER + SHIFT + E\")",
            "  o.rebind( \"super + shift + e\" , \"Mail\", \"mutt\")",
        ] {
            let text = format!("{OMARCHY}{line}\n");
            assert_eq!(state(&text), KeysState::Taken, "{line}");
            assert_eq!(with_keys(&text), None, "{line}");
        }
        // a comment naming them takes nothing
        let commented = format!("{OMARCHY}-- o.rebind(\"SUPER + SHIFT + E\", \"Email\", \"x\")\n");
        assert_eq!(state(&commented), KeysState::Free);
        // other keys with the same start are not these
        assert_eq!(state("o.bind(\"SUPER + SHIFT + ENTER\", nil, \"x\")"), KeysState::Free);
    }

    #[test]
    fn the_file_is_written_beside_itself_with_a_backup() {
        let dir = std::env::temp_dir().join(format!("pe-mail-keys-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("bindings.lua");
        std::fs::write(&file, OMARCHY).unwrap();
        let with = with_keys(OMARCHY).unwrap();
        write_beside(&file, OMARCHY, &with).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), with);
        assert_eq!(
            std::fs::read_to_string(dir.join("bindings.lua.inbox-classic-backup")).unwrap(),
            OMARCHY
        );
        // the backup keeps the first version
        write_beside(&file, &with, OMARCHY).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("bindings.lua.inbox-classic-backup")).unwrap(),
            OMARCHY
        );
        let left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(left.len(), 2, "{left:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
