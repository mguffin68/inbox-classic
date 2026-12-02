//! A large new account (step 42e of scripts/ui-e2e/SCENARIO.md): on an ImapKit of its own with 1,500 messages in its
//! Inbox, whose first summary FETCH the server holds 15 seconds and each later one 5 seconds, so its first download
//! takes a while. Its folders and its Inbox under All Inboxes come first, a spinner marks what is still downloading,
//! the empty Inbox says it is downloading, then the bar over the list and the status bar say how far, until it is done.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command as Process, Stdio};

use pe_core::i18n::{Text, tr, tr_args};
use pe_core::tree::{TreeList, TreeRowKind};

use super::*;

const COUNT: u64 = 1500;

/// An ImapKit of its own, `fill`ed and slowed (core/e2e/harness.mjs), running while its stdin is open: its IMAP and
/// SMTP ports
struct BigServer {
    child: Child,
    _stdin: ChildStdin,
    imap: u16,
    smtp: u16,
}

impl Drop for BigServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start_big_server() -> Result<BigServer, String> {
    let mut child = Process::new("node")
        .arg("harness.mjs")
        .current_dir(harness_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    let config = format!(
        r#"{{"users":{{"bigmail":{{"password":"bigpass"}}}},"fill":{{"INBOX":{COUNT}}},"script":[{{"on":"command","command":"UID FETCH","match":"ENVELOPE","nth":1,"times":1,"delay":15000}},{{"on":"command","command":"UID FETCH","match":"ENVELOPE","delay":5000}}]}}"#
    );
    writeln!(stdin, "{config}").map_err(|e| e.to_string())?;
    let stdout = child.stdout.take().ok_or("no stdout")?;
    let mut line = String::new();
    BufReader::new(stdout).read_line(&mut line).map_err(|e| e.to_string())?;
    let ports: Value = serde_json::from_str(&line).map_err(|e| format!("{e}: {line}"))?;
    let port = |name: &str| ports[name].as_u64().unwrap_or(0) as u16;
    Ok(BigServer {
        imap: port("imap"),
        smtp: port("smtp"),
        child,
        _stdin: stdin,
    })
}

/// "Downloading messages: 500 of 1,500" in the catalog's words
fn progress_words(done: u64, total: u64) -> String {
    tr_args(
        Text::FirstDownloadProgress,
        &[
            ("done", (&pe_core::grouped(done)).into()),
            ("total", (&pe_core::grouped(total)).into()),
        ],
    )
}

pub async fn large_new_account(d: &Driver) {
    d.step("a large new account");
    let server = match start_big_server() {
        Ok(server) => server,
        Err(error) => {
            d.check(false, &format!("the large account's ImapKit starts ({error})"));
            return;
        }
    };
    let core = &shell().core;
    let main = shell().main();
    let before: Vec<i64> = core.accounts().unwrap_or_default().iter().map(|a| a.id).collect();
    command(Command::NewAccount);
    if !add_account_at(d, "Big", "bigmail", "bigpass", false, (server.imap, server.smtp), true).await {
        d.check(false, "the large account is added");
        return;
    }
    let Some(account) = wait_for(30, || {
        core.accounts()
            .ok()?
            .iter()
            .map(|a| a.id)
            .find(|id| !before.contains(id))
    })
    .await
    else {
        d.check(false, "the large account is added");
        return;
    };

    // the folders and the Inbox under All Inboxes, before any message
    let inbox = wait_for(30, || {
        let folders = core.folders(account).ok()?;
        let inbox = folders.iter().find(|f| f.info.path == "INBOX")?.id;
        main.folders.row(inbox).map(|row| (inbox, row, folders.len()))
    })
    .await;
    let Some((inbox, row, folders)) = inbox else {
        d.check(false, "the large account's folders are in the tree");
        return;
    };
    let stored = core.folder(inbox).map_or(u64::MAX, |f| f.total);
    d.check(
        folders >= 5 && row.kind == TreeRowKind::AccountInbox && stored == 0,
        &format!(
            "its folders are in the tree and its Inbox under All Inboxes before any of its messages ({folders} folders, \
             {stored} messages stored)"
        ),
    );
    // the quiet marks: a spinner with the core's words as its tooltip on the heading and the folder downloading now
    // (the Inbox, whose row under All Inboxes follows it); a folder waiting its turn has none, its row says it waits
    let spinning = |id: i64| {
        let spinner = main.folders.download_spinner(id)?;
        let row = main.folders.row(id)?;
        (row.download_running && spinner.tooltip_text().is_some_and(|t| t == row.download_tooltip))
            .then_some(row.download_tooltip)
    };
    let heading = wait_for(30, || spinning(-account)).await;
    let inbox_tip = wait_for(30, || spinning(inbox)).await;
    d.check(
        heading.is_some() && inbox_tip.is_some(),
        &format!("its heading and its Inbox, downloading now, spin with the core's words ({heading:?}, {inbox_tip:?})"),
    );
    let archive = core
        .folders(account)
        .unwrap_or_default()
        .into_iter()
        .find(|f| f.info.path == "Archive")
        .map(|f| f.id)
        .unwrap_or(0);
    let waiting = main.folders.row(archive);
    let tip = main.folders.row_tooltip(archive);
    d.check(
        waiting
            .as_ref()
            .is_some_and(|row| row.downloading && !row.download_running)
            && main.folders.download_spinner(archive).is_none()
            && tip.as_deref() == Some(tr(Text::FirstDownloadWaiting).as_str()),
        &format!("Archive, waiting its turn, has no spinner, its tooltip says it waits ({tip:?})"),
    );

    // its Inbox, still empty: downloading, not an empty folder
    main.folders.select(inbox, false);
    let empty = wait_for(20, || {
        let words = main.empty_words()?;
        (rows() == 0 && words.0 == tr(Text::FirstDownloadStarting)).then_some(words)
    })
    .await;
    d.check(
        empty
            .as_ref()
            .is_some_and(|(_, note, spinner)| *note == tr(Text::FirstDownloadNote) && *spinner),
        &format!("the empty Inbox says it is downloading, newest first, with a spinner ({empty:?})"),
    );
    d.shot(&main_window(), "new-account-1-folders").await;

    // the first batch: the newest messages, the bar and the status bar say how far
    let bar = wait_for(60, || {
        let (text, fraction) = main.download_bar()?;
        (rows() > 0 && text == progress_words(500, COUNT)).then_some(fraction)
    })
    .await;
    d.check(
        bar.is_some_and(|fraction| (fraction - 500.0 / COUNT as f64).abs() < 0.01),
        &format!("the bar over the list says Downloading messages: 500 of 1,500, a third done ({bar:?})"),
    );
    let newest = listed_in_folder(inbox, 0, 1)
        .first()
        .map(|m| m.info.subject.clone())
        .unwrap_or_default();
    d.check(
        newest == format!("Message {COUNT}"),
        &format!("the newest messages come first ({newest})"),
    );
    let expected = core.download_status_text().ok().flatten();
    let status = main.status_texts().0;
    d.check(
        expected.as_ref().is_some_and(|e| *e == status),
        &format!("the status bar says the account's progress ({status})"),
    );
    d.shot(&main_window(), "new-account-2-downloading").await;

    // done: nothing of it left
    let done = wait_until(120, || {
        core.list_download(TreeList::Folder, inbox).ok().flatten().is_none()
            && main.download_bar().is_none()
            && !main.folders.any_downloading()
            && main.folders.download_spinner(inbox).is_none()
            && messages_listed() == COUNT as u32
    })
    .await;
    d.check(
        done,
        &format!(
            "once downloaded, the bar and the spinners are gone and the list has all {COUNT} ({})",
            messages_listed()
        ),
    );
    let cleared = wait_until(30, || {
        core.download_status_text().ok().flatten().is_none() && Some(main.status_texts().0) != expected
    })
    .await;
    let status = main.status_texts().0;
    d.check(cleared, &format!("the status bar no longer says how far ({status})"));
    d.shot(&main_window(), "new-account-3-done").await;

    // the account removed again: the tree as before
    let _ = core.remove_account(account);
    main.reload();
    d.check(
        wait_until(20, || core.accounts().is_ok_and(|a| a.len() == before.len())).await,
        "the large account is removed again",
    );
    select_folder("Inbox");
    drop(server);
}
