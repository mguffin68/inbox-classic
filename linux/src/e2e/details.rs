//! A message's details: the line under its sender, cut short for a long list of recipients, clicked open in place to
//! show everyone it is to in full, how it came to the provider and who signed it; clicked again, folded. Then the same
//! in a frame of its conversation that is not the selected one.

use super::steps::{date_now, folder_id, open_by_subject};
use super::*;

pub(super) const SUBJECT: &str = "Everyone at the shop";
const LAST: &str = "hieronymus.featherstonehaugh@shop.example";

/// A message from the shop to eight people with long names, over TLS 1.3 as the provider's Received line says, its
/// domain's signature passed by the provider
pub(super) fn message(subject: &str, id: &str, reply_to: Option<&str>, minutes: i32) -> String {
    let names = [
        "Annabel Fairweather-Lindqvist",
        "Bartholomew Okonkwo-Raskin",
        "Cordelia Vanterpool",
        "Dashiell Montgomery-Ashby",
        "Evangelina Throckmorton",
        "Florentyna Wojciechowska",
        "Gwendolyn Abernathy-Pryce",
    ];
    let mut to: Vec<String> = names
        .iter()
        .map(|n| {
            format!(
                "{n} <{}@shop.example>",
                n.split(' ').next().unwrap_or_default().to_lowercase()
            )
        })
        .collect();
    to.push(format!("Hieronymus Featherstonehaugh <{LAST}>"));
    let thread = reply_to
        .map(|r| format!("In-Reply-To: <{r}>\r\nReferences: <{r}>\r\n"))
        .unwrap_or_default();
    format!(
        "Received: from mail.shop.example (mail.shop.example. [192.0.2.10]) by mx.inboxclassic.test with ESMTPS id \
         d1 (version=TLS1_3 cipher=TLS_AES_256_GCM_SHA384); {date}\r\n\
         Authentication-Results: mx.inboxclassic.test; dkim=pass header.d=shop.example; spf=pass\r\n\
         From: Shop Team <team@shop.example>\r\nTo: {to}, testuser@inboxclassic.test\r\nSubject: {subject}\r\n\
         Date: {date}\r\nMessage-ID: <{id}>\r\n{thread}MIME-Version: 1.0\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\r\nThe shop opens at nine tomorrow.\r\n",
        date = date_now(minutes),
        to = to.join(", ")
    )
}

/// Whether `rows` name everyone in full, the TLS 1.3 transit and the shop's signature
fn complete(rows: &[(String, String)]) -> bool {
    let value = |label: String| rows.iter().find(|(l, _)| *l == label).map(|(_, v)| v.clone());
    value(t!(HeaderTo)).is_some_and(|to| to.contains(LAST))
        && value(t!(HeaderFrom)).is_some_and(|from| from.contains("team@shop.example"))
        && value(t!(DetailsTransit)) == Some(t!(DetailsTransitTlsVersion, version = "1.3"))
        && value(t!(DetailsSignedBy)).as_deref() == Some("shop.example")
}

pub async fn details(d: &Driver) {
    d.step("a message's details");
    let main = shell().main();
    let Some(inbox) = folder_id("Inbox") else {
        d.check(false, "the tree has the Inbox");
        return;
    };
    select_folder("Inbox");
    wait_until(10, || main.selected_name() == "Inbox").await;
    let added = d
        .add_message(&message(SUBJECT, "everyone@shop.example", None, -30), &[])
        .is_ok();
    run_command(Command::Sync);
    d.check(
        added && open_by_subject(inbox, SUBJECT).await,
        "the shop's message to eight people opens",
    );
    let stack = main.reader.stack.clone();
    let cut = wait_until(15, || {
        stack
            .details(0)
            .is_some_and(|(line, cut, _)| cut && line.contains("Annabel"))
    })
    .await;
    d.check(
        cut,
        &format!(
            "the line under its sender is cut short ({:?})",
            stack.details(0).map(|l| l.0)
        ),
    );
    d.shot(main.window(), "read-header-details-folded").await;
    stack.press_details(0);
    let open = wait_until(5, || stack.details(0).is_some_and(|(_, _, rows)| complete(&rows))).await;
    d.check(
        open,
        &format!(
            "clicked, the header shows the details: everyone in full, the delivery over TLS 1.3 and the shop's signature ({:?})",
            stack.details(0)
        ),
    );
    d.check(
        stack
            .details(0)
            .is_some_and(|(line, ..)| line == t!(UiConversationHideDetails)),
        "the line says Hide Details",
    );
    d.shot(main.window(), "read-header-details").await;
    let styles = adw::StyleManager::default();
    styles.set_color_scheme(adw::ColorScheme::ForceDark);
    wait_until(5, || styles.is_dark()).await;
    d.shot(main.window(), "read-header-details-dark").await;
    styles.set_color_scheme(adw::ColorScheme::Default);
    wait_until(5, || !styles.is_dark()).await;
    stack.press_details(0);
    d.check(
        wait_until(5, || {
            stack
                .details(0)
                .is_some_and(|(line, _, rows)| rows.is_empty() && line.contains("Annabel"))
        })
        .await,
        "clicked again, the details fold back into the line",
    );

    // a reply: the conversation's frames, the details of the one not selected
    let reply = message(
        &format!("Re: {SUBJECT}"),
        "everyone-2@shop.example",
        Some("everyone@shop.example"),
        -20,
    );
    let added = d.add_message(&reply, &[]).is_ok();
    run_command(Command::Sync);
    // the conversation's row, once the two are threaded
    let core = &shell().core;
    let head = || {
        main.list_view()
            .rows(core, 0, 100)
            .ok()?
            .into_iter()
            .position(|m| m.info.subject == SUBJECT && m.thread.is_some_and(|t| t.count == 2))
    };
    let threaded = match wait_for(30, head).await {
        Some(at) => {
            // shown alone before: another row first, so selecting it shows it anew, as a conversation
            select_row(if at == 0 { 1 } else { 0 }).await;
            select_row(at as u32).await;
            wait_until(15, || main.reader.shows_conversation()).await
        }
        None => false,
    };
    let rows: Vec<(String, Option<u32>)> = main
        .list_view()
        .rows(core, 0, 100)
        .unwrap_or_default()
        .into_iter()
        .map(|m| (m.info.subject.clone(), m.thread.map(|t| t.count)))
        .collect();
    d.check(
        added && threaded,
        &format!("the reply comes into the conversation ({rows:?})"),
    );
    command(Command::OpenAllMessages);
    let together = wait_until(20, || stack.frames().len() == 2).await;
    let unselected = stack.shown().iter().filter(|s| s.1).position(|s| !s.2).unwrap_or(0);
    stack.press_details(unselected);
    d.check(
        together
            && wait_until(5, || {
                stack.details(unselected).is_some_and(|(_, _, rows)| complete(&rows))
            })
            .await,
        &format!(
            "in a conversation, a frame not selected opens its details too ({:?}, {:?})",
            stack.shown(),
            stack.details(unselected)
        ),
    );
    d.shot(main.window(), "read-header-details-conversation").await;
    stack.press_details(unselected);
}
