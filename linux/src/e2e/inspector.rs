//! The Message Inspector step of the UI test (docs/message-inspector-plan.md): Message > Advanced and its commands on
//! the newsletter (mixed > related > HTML and a PNG, and a PDF; the PNG's base64 is one 12,089 character line, a
//! warning, and the HTML has no plain text alternative, a note), the Inspector's tabs with the PNG part selected, the strip on the PDF decoded, the
//! dark look, Copy BODYSTRUCTURE and Copy Message Location.

use super::*;
use crate::inspector::{Inspector, windows};

/// The inspector of the newsletter, once it shows the message and the server's BODYSTRUCTURE
async fn inspector_ready() -> Option<Rc<Inspector>> {
    let found = wait_for(20, || windows().into_iter().next()).await?;
    wait_until(20, || found.part_count() > 0 && found.wire_here()).await;
    pause(500).await;
    Some(found)
}

pub(super) async fn inspector(d: &Driver) {
    d.step("Message > Advanced");
    select_folder("Inbox");
    steps::select_subject(NEWSLETTER).await;
    let mailbox = shell().main();
    let list_view: gtk::Widget = mailbox.list.view.clone().upcast();
    mailbox.message_menu(&list_view, 60.0, 60.0);
    let labels = menu_labels(mailbox.message_popover.borrow().as_ref());
    d.check(
        labels
            .iter()
            .any(|l| l == &crate::words::plain(crate::words::Text::MenuAdvanced)),
        &format!("the message's right-click menu has Advanced ({})", labels.join(", ")),
    );
    if let Some(popover) = mailbox.message_popover.borrow().as_ref() {
        popover.popdown();
    }
    mailbox.advanced_menu_at(&list_view, 60.0, 60.0);
    let labels = menu_labels(mailbox.message_popover.borrow().as_ref());
    d.check(
        [
            Command::InspectMessage,
            Command::CopyBodystructure,
            Command::CopyMessageLocation,
            Command::DownloadAgain,
        ]
        .iter()
        .all(|c| labels.iter().any(|l| l == c.label())),
        &format!(
            "Advanced has Inspect Message, Copy BODYSTRUCTURE, Copy Message Location and Download Message Again ({})",
            labels.join(", ")
        ),
    );
    d.shot(&main_window(), "inspect-0-menu").await;
    if let Some(popover) = mailbox.message_popover.borrow().as_ref() {
        popover.popdown();
    }

    d.step("the Message Inspector: Outline");
    command(Command::InspectMessage);
    let Some(inspector) = inspector_ready().await else {
        d.blocked("Inspect Message opens the Message Inspector");
        return;
    };
    let title = inspector.window.title().unwrap_or_default();
    d.check(
        title == format!("Message Inspector: {NEWSLETTER}"),
        &format!("Inspect Message opens the Message Inspector of the newsletter ({title})"),
    );
    d.check(
        inspector.tabs.visible_child_name().as_deref() == Some("structure"),
        "on its Structure tab",
    );
    d.check(
        inspector.part_count() == 5,
        &format!("the outline has the message's five parts ({})", inspector.part_count()),
    );
    // the picture's base64 on one long line (a warning), and HTML without a plain text alternative (a note)
    let two = t!(InspectProblemCount, count = 2);
    d.check(
        inspector.problems_label() == two,
        &format!(
            "and says it has two problems ({}: {:?})",
            inspector.problems_label(),
            inspector.problem_lines()
        ),
    );
    d.check(inspector.wire_here(), "the server's BODYSTRUCTURE is fetched");
    let png = inspector.part_where(|p| p.content_type == "image/png");
    d.check(png.is_some(), "the picture is a part of its own");
    let png = png.unwrap_or(0);
    inspector.select(png);
    pause(300).await;
    d.shot(&inspector.window, "inspect-1-outline").await;

    d.step("Wire");
    inspector.wire_button.set_active(true);
    inspector.hints.set_active(true);
    pause(300).await;
    let wire = Inspector::text(&inspector.wire_view);
    d.check(
        wire.lines().any(|l| l.trim_start().starts_with("1.2 ")),
        "Wire shows the server's BODYSTRUCTURE, a part's number before its line",
    );
    d.check(
        wire.contains("encoding: \"BASE64\""),
        "with the names of its fields while Hints is on",
    );
    d.shot(&inspector.window, "inspect-2-wire").await;
    inspector.hints.set_active(false);
    pause(200).await;
    d.check(
        !Inspector::text(&inspector.wire_view).contains("encoding:"),
        "and without them when it is off",
    );
    inspector.hints.set_active(true);

    d.step("Headers and Source");
    inspector.tabs.set_visible_child_name("headers");
    pause(300).await;
    let headers = Inspector::text(&inspector.headers_view);
    d.check(
        headers.lines().any(|l| {
            l.trim_start()
                .split_once("  ")
                .is_some_and(|(_, rest)| rest.starts_with("Content-Type: image/png"))
        }),
        &format!("Headers shows the picture's MIME header ({headers})"),
    );
    d.shot(&inspector.window, "inspect-3-headers").await;
    inspector.tabs.set_visible_child_name("source");
    pause(500).await;
    let marked = inspector.source_marked();
    d.check(
        marked.starts_with("Content-Type: image/png") && !marked.contains("iVBOR"),
        &format!("Source marks the picture's header lines ({marked})"),
    );
    d.shot(&inspector.window, "inspect-4-source").await;

    d.step("the strip: a part decoded");
    let pdf = inspector
        .part_where(|p| p.content_type == "application/pdf")
        .unwrap_or(0);
    inspector.tabs.set_visible_child_name("structure");
    inspector.outline_button.set_active(true);
    inspector.select(pdf);
    inspector.decoded.set_active(true);
    pause(300).await;
    let content = Inspector::text(&inspector.content_view);
    d.check(
        content.starts_with("00000000  25 50 44 46"),
        &format!(
            "the PDF part decoded shows as hex ({})",
            content.lines().next().unwrap_or_default()
        ),
    );
    d.check(
        inspector.content_note().contains("BINARY[2]") && inspector.content_note().contains("application/pdf"),
        &format!("with a line that says what it is ({})", inspector.content_note()),
    );
    d.shot(&inspector.window, "inspect-5-decoded").await;

    d.step("the inspector in the dark");
    inspector.select(png);
    let styles = adw::StyleManager::default();
    styles.set_color_scheme(adw::ColorScheme::ForceDark);
    wait_until(5, || styles.is_dark()).await;
    pause(500).await;
    d.shot(&inspector.window, "inspect-6-dark").await;
    styles.set_color_scheme(adw::ColorScheme::Default);
    wait_until(5, || !styles.is_dark()).await;

    d.step("Copy BODYSTRUCTURE and Copy Message Location");
    click(inspector.window.upcast_ref(), "inspector-copy-bodystructure");
    let copied = inspector
        .window
        .clipboard()
        .read_text_future()
        .await
        .ok()
        .flatten()
        .map(|t| t.to_string())
        .unwrap_or_default();
    d.check(
        copied.starts_with("(((") && copied.contains("\"MIXED\""),
        &format!("Copy BODYSTRUCTURE copies the server's BODYSTRUCTURE ({copied})"),
    );
    inspector.window.close();
    wait_until(10, || windows().is_empty()).await;
    run_command(Command::CopyMessageLocation);
    pause(300).await;
    let location = main_window()
        .clipboard()
        .read_text_future()
        .await
        .ok()
        .flatten()
        .map(|t| t.to_string())
        .unwrap_or_default();
    d.check(
        location.starts_with("imap://") && location.contains("/INBOX;UIDVALIDITY="),
        &format!("Copy Message Location copies its IMAP URL ({location})"),
    );

    d.step("Download Message Again");
    run_command(Command::DownloadAgain);
    let reader = shell().main().reader.clone();
    d.check(
        wait_until(20, || {
            reader.has_view() && reader.subject().as_deref() == Some(NEWSLETTER)
        })
        .await,
        "Download Message Again shows the message again once it is downloaded",
    );
}
