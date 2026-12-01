//! The first download of a new account's folders as the windows show it: the folder tree's quiet mark
//! (`PeTreeRow` `downloading`), a bar over the list with its progress and the words in the middle of a list still
//! empty (`pe_list_download`), and the account's progress in the status bar (`pe_download_status_text`). All of them
//! are read again on `DownloadProgress`.

use std::ffi::c_char;
use std::ptr::null_mut;

use crate::core::{PeCore, PeTreeList, with};
use crate::{free_strings, into_c_string};

/// The first download of the folders a list shows
#[repr(C)]
#[derive(Debug)]
pub struct PeFirstDownload {
    /// False when every folder of the list is downloaded (nothing to show); every other field is then empty
    pub shown: bool,
    /// Its words for the bar over the list: "Downloading messages: 1,240 of 35,227", "Downloading messages…" before
    /// the total is known, "Waiting to download messages…"
    pub text: *mut c_char,
    /// The title in the middle of a list still empty: "Downloading messages…" or "Waiting to download messages…"
    pub title: *mut c_char,
    /// Under that title: that messages appear as they are downloaded, the newest first
    pub note: *mut c_char,
    /// For a progress bar: `done` of `total` messages; `total` 0 when it is not known yet (a bar showing activity
    /// without an amount)
    pub done: u64,
    pub total: u64,
    /// A download runs now, rather than waits
    pub running: bool,
}

/// The first download of the folders of the list of a tree row (`PeTreeRow` `list` and `folder`): a folder's, or the
/// Inboxes, Sent Items or Drafts of every account. `shown` false when they are all downloaded, and always for Flagged
/// and a heading. Read it again on `DownloadProgress` and when the list changes. Free with `pe_first_download_free`.
///
/// # Safety
/// `core` must be a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_list_download(core: *const PeCore, list: PeTreeList, folder: i64) -> PeFirstDownload {
    // SAFETY: as the caller guarantees
    let download = unsafe {
        with(core, None, |core| {
            core.list_download(list.into(), folder).ok().flatten()
        })
    };
    match download {
        Some(download) => PeFirstDownload {
            shown: true,
            text: into_c_string(download.text),
            title: into_c_string(download.title),
            note: into_c_string(download.note),
            done: download.done,
            total: download.total,
            running: download.running,
        },
        None => PeFirstDownload {
            shown: false,
            text: null_mut(),
            title: null_mut(),
            note: null_mut(),
            done: 0,
            total: 0,
            running: false,
        },
    }
}

/// Frees the strings of a `PeFirstDownload`
///
/// # Safety
/// `download` must come from `pe_list_download`, not freed before.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_first_download_free(download: PeFirstDownload) {
    // SAFETY: as the caller guarantees
    unsafe { free_strings(&[download.text, download.title, download.note]) }
}

/// The status bar's words while an account's folders are downloaded for the first time ("Downloading messages for
/// Work: 1,240 of 52,310"), in place of "Checking for new messages..." and "Done"; NULL when none is. Read it again
/// on `DownloadProgress`. Free with `pe_string_free`.
///
/// # Safety
/// `core` must be a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pe_download_status_text(core: *const PeCore) -> *mut c_char {
    // SAFETY: as the caller guarantees
    let text = unsafe { with(core, None, |core| core.download_status_text().ok().flatten()) };
    text.map_or(null_mut(), into_c_string)
}
