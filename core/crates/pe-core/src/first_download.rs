//! The first download of an account's folders, which the windows show while it lasts, so a new account with tens of
//! thousands of messages does not look broken while they come: a mark on the rows of the folder tree, a bar over the
//! list ("Downloading messages: 1,240 of 35,227") and words in its middle while it is still empty, and the account's
//! progress in the status bar.
//!
//! A folder's first download is done once a sync went through to its end (`pe_sync::first_download_done`, kept in the
//! store, so a download cut short by quitting goes on and is shown again after a restart). How far a running one is
//! and the totals the server told (STATUS, asked once the folder list is known) are kept here while the core runs.
//! [`Event::DownloadProgress`] tells the windows to read them again.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard};

use pe_i18n::{Text, tr, tr_args};
use pe_store::{AccountId, Folder, FolderId, Scope};
use pe_sync::{Progress, first_download_done};

use crate::tree::TreeList;
use crate::{Core, Result};

/// The first download of the folders of a list, as the windows show it
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FirstDownload {
    /// Its words for the bar over the list and the folder tree's tooltip: "Downloading messages: 1,240 of 35,227",
    /// "Downloading messages…" before the total is known, "Waiting to download messages…" while the account's sync
    /// is on other folders or not running
    pub text: String,
    /// The title in the middle of a list still empty: "Downloading messages…", or "Waiting to download messages…"
    pub title: String,
    /// Under that title: that the messages come in as they are downloaded, the newest first
    pub note: String,
    /// The messages in the store and on the server, for a progress bar; `total` 0 when it is not known (a bar that
    /// shows activity without an amount)
    pub done: u64,
    pub total: u64,
    /// A download runs now (not waiting)
    pub running: bool,
}

/// What the core keeps of the first downloads under way
#[derive(Default)]
pub(crate) struct FirstDownloads {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// The folders whose first download runs now, with their account and how far it is
    running: HashMap<FolderId, (AccountId, Progress)>,
    /// How many messages the server said a folder waiting for its first download has (STATUS)
    totals: HashMap<FolderId, u64>,
    /// The accounts whose sync downloads folders for the first time now
    accounts: HashSet<AccountId>,
    /// The folders the server refused this run: not shown as waiting, as they would wait for good
    refused: HashSet<FolderId>,
}

impl FirstDownloads {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The sync of `account` downloads folders for the first time, of which the server has `totals` messages
    pub(crate) fn account_started(&self, account: AccountId, totals: Vec<(FolderId, u64)>) {
        let mut state = self.state();
        state.accounts.insert(account);
        state.totals.extend(totals);
    }

    /// The sync of `account` ended: its folders not done wait for the next one
    pub(crate) fn account_ended(&self, account: AccountId) -> bool {
        self.state().accounts.remove(&account)
    }

    /// How far the first download of `folder` of `account` is now
    pub(crate) fn progress(&self, account: AccountId, folder: FolderId, progress: Progress) {
        let mut state = self.state();
        state.refused.remove(&folder);
        state.totals.insert(folder, progress.total);
        state.running.insert(folder, (account, progress));
    }

    /// The sync of `folder` ended; true when it was downloading for the first time
    pub(crate) fn folder_ended(&self, folder: FolderId) -> bool {
        self.state().running.remove(&folder).is_some()
    }

    /// The server refused `folder`: it is not shown waiting for the rest of the run
    pub(crate) fn refused(&self, folder: FolderId) {
        self.state().refused.insert(folder);
    }

    /// The account went, its worker stopped halfway: what was kept of it
    pub(crate) fn forget(&self, account: AccountId) {
        let mut state = self.state();
        state.accounts.remove(&account);
        state.running.retain(|_, (of, _)| *of != account);
    }

    /// How far the first download of `folders` is, summed: None when none of them waits for it
    fn sum<'a>(&self, folders: impl IntoIterator<Item = &'a Folder>) -> Option<FirstDownload> {
        let state = self.state();
        let mut sum = FirstDownload::default();
        let mut any = false;
        for folder in folders {
            if first_download_done(folder) || state.refused.contains(&folder.id) {
                continue;
            }
            any = true;
            match state.running.get(&folder.id) {
                Some((_, progress)) => {
                    sum.running = true;
                    sum.done += progress.done;
                    sum.total += progress.total;
                }
                None => {
                    sum.done += folder.total;
                    sum.total += state.totals.get(&folder.id).copied().unwrap_or(0);
                }
            }
        }
        any.then_some(sum)
    }

    /// Whether the server refused `folder` this run
    pub(crate) fn was_refused(&self, folder: FolderId) -> bool {
        self.state().refused.contains(&folder)
    }

    /// Whether the sync of `account` downloads folders for the first time now
    fn account_running(&self, account: AccountId) -> bool {
        self.state().accounts.contains(&account)
    }
}

/// "1,240 of 35,227" in the words of the catalog: `progress` with its numbers grouped
fn progress_words(text: Text, done: u64, total: u64, account: Option<&str>) -> String {
    let (done, total) = (crate::text::grouped(done.min(total)), crate::text::grouped(total));
    let mut args = vec![("done", (&done).into()), ("total", (&total).into())];
    if let Some(account) = account {
        args.push(("account", account.into()));
    }
    tr_args(text, &args)
}

/// The words of a first download: how far it is, that it began, or that it waits
fn words(mut download: FirstDownload) -> FirstDownload {
    download.text = match (download.running, download.total) {
        (false, _) => tr(Text::FirstDownloadWaiting),
        (true, 0) => tr(Text::FirstDownloadStarting),
        (true, total) => progress_words(Text::FirstDownloadProgress, download.done, total, None),
    };
    download.title = tr(if download.running {
        Text::FirstDownloadStarting
    } else {
        Text::FirstDownloadWaiting
    });
    download.note = tr(Text::FirstDownloadNote);
    download.done = download.done.min(download.total);
    download
}

/// The folder tree's marks while first downloads wait or run: of each folder, and of each account, by id, the
/// mark's tooltip and whether the download runs now
#[derive(Default)]
pub(crate) struct TreeDownloads {
    pub(crate) folders: HashMap<FolderId, (String, bool)>,
    pub(crate) accounts: HashMap<AccountId, (String, bool)>,
}

impl Core {
    /// The first download of the folders `list` shows (`folder` for a folder's own list), for the bar over the list
    /// and the middle of an empty one; None when they are all downloaded (Flagged and a heading: always)
    pub fn list_download(&self, list: TreeList, folder: FolderId) -> Result<Option<FirstDownload>> {
        let folders: Vec<Folder> = match list.scope(folder) {
            Some(Scope::Folder(id)) => vec![self.store().folder(id)?],
            Some(scope @ (Scope::AllInboxes | Scope::AllSent | Scope::AllDrafts)) => self
                .accounts_with_folders()?
                .into_iter()
                .flat_map(|(_, folders)| folders)
                .filter(|f| scope.includes(&f.info))
                .collect(),
            _ => return Ok(None),
        };
        Ok(self.first_downloads.sum(&folders).map(words))
    }

    /// The status bar's words while the sync of an account downloads its folders for the first time: "Downloading
    /// messages for Work: 1,240 of 52,310" (every folder of it the server counted), of several accounts the sum
    /// without a name. None when no first download runs.
    pub fn download_status_text(&self) -> Result<Option<String>> {
        // asked on every sync of every account: nothing read while no first download runs
        if self.first_downloads.state().accounts.is_empty() {
            return Ok(None);
        }
        let mut running: Vec<(String, FirstDownload)> = Vec::new();
        for (account, title) in self.titles()? {
            if !self.first_downloads.account_running(account.id) {
                continue;
            }
            let folders = self.store().folders(account.id)?;
            if let Some(sum) = self.first_downloads.sum(&folders) {
                running.push((title, sum));
            }
        }
        let (done, total) = running.iter().fold((0, 0), |(d, t), (_, s)| (d + s.done, t + s.total));
        Ok(match running.as_slice() {
            [] => None,
            [(title, _)] if total == 0 => Some(tr_args(
                Text::FirstDownloadAccountStarting,
                &[("account", title.into())],
            )),
            [(title, _)] => Some(progress_words(Text::FirstDownloadAccount, done, total, Some(title))),
            _ if total == 0 => Some(tr(Text::FirstDownloadStarting)),
            _ => Some(progress_words(Text::FirstDownloadProgress, done, total, None)),
        })
    }

    /// The folder tree's download marks of `accounts`: each folder whose first download waits or runs, and each
    /// account with such a folder, with their tooltips and whether it runs now
    pub(crate) fn tree_downloads(&self, accounts: &[(pe_store::Account, Vec<Folder>)]) -> TreeDownloads {
        let mut marks = TreeDownloads::default();
        for (account, folders) in accounts {
            for folder in folders {
                if let Some(sum) = self.first_downloads.sum([folder]) {
                    let running = sum.running;
                    marks.folders.insert(folder.id, (words(sum).text, running));
                }
            }
            if let Some(sum) = self.first_downloads.sum(folders) {
                let running = sum.running;
                marks.accounts.insert(account.id, (words(sum).text, running));
            }
        }
        marks
    }
}
