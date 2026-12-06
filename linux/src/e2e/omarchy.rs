//! Omarchy's mail keys (SCENARIO.md, Omarchy): Preferences gives Super+Shift+E and Super+Shift+Alt+E to Inbox Classic
//! in a key bindings file of the test's own, and takes them back, leaving the file as it was; a file whose own lines
//! use the keys is left alone.

use super::*;
use crate::mail_keys::{self, KeysState};

/// Omarchy 4's bindings.lua as it comes, with one binding of the user's
const BINDINGS: &str = "-- Keep only your personal keybinding overrides here. Add new bindings with\n\
                        -- o.bind or replace defaults with o.rebind.\n\
                        o.bind(\"SUPER + SHIFT + R\", \"SSH\", \"xdg-terminal-exec -e ssh my-server\")\n";

pub async fn mail_keys(d: &Driver) {
    d.step("Omarchy's mail keys");
    let dir = d.out.join("omarchy-hypr");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("bindings.lua");
    let _ = std::fs::write(&file, BINDINGS);
    mail_keys::use_test_path(Some(file.clone()));

    command(Command::Options);
    let Some(dialog) = wait_dialog(10, "preferences-dialog").await else {
        mail_keys::use_test_path(None);
        return d.check(false, "Preferences opens");
    };
    preferences_page(&dialog, SettingsPage::General);
    let root: gtk::Widget = dialog.clone().upcast();
    let row = wait_for(10, || {
        setting_row(&root, Setting::OmarchyMailKeys).and_downcast::<adw::SwitchRow>()
    })
    .await;
    d.check(
        row.as_ref()
            .is_some_and(|row| row.is_visible() && row.is_sensitive() && !row.is_active()),
        "on Omarchy, General has the mail keys' switch, off",
    );
    if let Some(row) = &row {
        if let Some(widget) = row.parent() {
            widget.grab_focus();
        }
        row.set_active(true);
        let written = std::fs::read_to_string(&file).unwrap_or_default();
        d.check(
            mail_keys::state(&written) == KeysState::Ours
                && written.starts_with(BINDINGS)
                && written.contains("o.rebind(\"SUPER + SHIFT + E\", \"Email\", { launch = \"inbox-classic\"")
                && written.contains(
                    "o.rebind(\"SUPER + SHIFT + ALT + E\", \"New email\", { launch = \"inbox-classic mailto:\" })",
                ),
            "on, the keys open Inbox Classic and a new message, the user's own line kept",
        );
        d.check(
            std::fs::read_to_string(dir.join("bindings.lua.inbox-classic-backup"))
                .ok()
                .as_deref()
                == Some(BINDINGS),
            "the file as it was is kept beside it",
        );
        d.shot(&dialog, "omarchy-3-mail-keys").await;
        row.set_active(false);
        d.check(
            std::fs::read_to_string(&file).ok().as_deref() == Some(BINDINGS),
            "off, the file is byte for byte as it was",
        );
    }
    dialog.close();
    wait_gone(10, "preferences-dialog").await;

    // the question once Inbox Classic is the default mail app (asked here directly: the test's app is not installed,
    // so Make Default Mail App stops before it)
    let main = main_window();
    let window = main.clone();
    crate::app::spawn(async move { crate::app::offer_mail_keys(&window, &t!(GtkDefaultAppNow)).await });
    let question = wait_alert(10).await;
    d.check(
        question
            .as_ref()
            .is_some_and(|q| alert_text(q).contains(&t!(GtkOmarchyMailKeysQuestion))),
        "with the keys free, Inbox Classic asks whether Super+Shift+E should open it",
    );
    if let Some(question) = &question {
        d.shot(&main, "omarchy-4-mail-keys-question").await;
        answer(question, "use");
    }
    d.check(
        wait_until(10, || {
            std::fs::read_to_string(&file).is_ok_and(|text| mail_keys::state(&text) == KeysState::Ours)
        })
        .await,
        "Use the Keys gives them to Inbox Classic",
    );
    let _ = mail_keys::set(false);
    d.check(
        std::fs::read_to_string(&file).ok().as_deref() == Some(BINDINGS),
        "and turned off again, the file is as it was",
    );

    // the user's own line for the keys: the switch is greyed and says why
    let _ = std::fs::write(
        &file,
        format!("{BINDINGS}o.rebind(\"SUPER + SHIFT + E\", \"Email\", {{ launch = \"thunderbird\" }})\n"),
    );
    command(Command::Options);
    if let Some(dialog) = wait_dialog(10, "preferences-dialog").await {
        preferences_page(&dialog, SettingsPage::General);
        let root: gtk::Widget = dialog.clone().upcast();
        let row = wait_for(10, || {
            setting_row(&root, Setting::OmarchyMailKeys).and_downcast::<adw::SwitchRow>()
        })
        .await;
        d.check(
            row.as_ref().is_some_and(|row| {
                !row.is_sensitive() && row.subtitle().is_some_and(|s| s == t!(GtkOmarchyMailKeysTaken))
            }),
            "with the user's own binding of the keys, the switch is greyed and says why",
        );
        dialog.close();
        wait_gone(10, "preferences-dialog").await;
    }

    // off Omarchy, no switch
    mail_keys::use_test_path(None);
    command(Command::Options);
    if let Some(dialog) = wait_dialog(10, "preferences-dialog").await {
        preferences_page(&dialog, SettingsPage::General);
        let root: gtk::Widget = dialog.clone().upcast();
        pause(500).await;
        d.check(
            setting_row(&root, Setting::OmarchyMailKeys).is_none(),
            "off Omarchy, there is no such switch",
        );
        dialog.close();
        wait_gone(10, "preferences-dialog").await;
    }
}
