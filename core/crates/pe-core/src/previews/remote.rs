//! The pictures on the internet a message's text shows, once the user allowed them (docs/omarchy-pictures-plan.md,
//! part B). pe-html routes each to a preview address of its document; here the core fetches it from its public
//! address (pe-net `picture`: never this computer or the user's own network, through the system's proxy) and hands
//! the bytes to the render thread as any picture of the text, so the web view only ever decodes the core's encode.
//!
//! Limits: [`AT_ONCE`] fetches of a view at a time and [`AT_ONCE_ALL`] of all views, [`MAX_PICTURE`] bytes and
//! [`PICTURE_TIME`] each, [`MAX_VIEW`] bytes and [`MAX_PICTURES`] pictures for all of a view's (the rest show
//! nothing); a view that ended takes nothing more, fetched or not. What is fetched is kept in memory ([`MAX_CACHED`] bytes, the oldest dropped first) so a
//! message shown again does not fetch again; a decrypted part's pictures are not kept. A picture that can not be
//! fetched is answered with a transparent pixel, as a browser shows nothing for a picture it can not load.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use pe_net::picture::{PictureRequest, fetch_picture};
use pe_net::proxy::{Endpoint, Proxy};
use pe_preview::{Outcome, Request, What};

use super::{Files, InlineFile, Picture, PreviewMime, lock, record, unpoisoned};
use crate::{Core, EventSink};

/// Fetches of one view at a time
pub(crate) const AT_ONCE: usize = 6;
/// Fetches of all views at a time
pub(crate) const AT_ONCE_ALL: usize = 10;
/// The most pictures on the internet fetched for one view
pub(crate) const MAX_PICTURES: usize = 100;
/// The largest picture fetched
pub(crate) const MAX_PICTURE: usize = 10 * 1024 * 1024;
/// How long one picture may take, redirects included
pub(crate) const PICTURE_TIME: Duration = Duration::from_secs(30);
/// The most bytes of pictures fetched for one view
pub(crate) const MAX_VIEW: usize = 60 * 1024 * 1024;
/// The most bytes kept in memory for pictures shown again
const MAX_CACHED: usize = 64 * 1024 * 1024;

/// What the core keeps for the pictures on the internet
pub(crate) struct Remote {
    /// The tests' picture server on this computer, the one place there that may be asked
    /// ([`Core::use_test_picture_server`])
    pub server: OnceLock<Endpoint>,
    cache: Mutex<Cache>,
    /// The fetches of all views at a time
    all: Arc<tokio::sync::Semaphore>,
}

impl Default for Remote {
    fn default() -> Self {
        Remote {
            server: OnceLock::new(),
            cache: Mutex::default(),
            all: Arc::new(tokio::sync::Semaphore::new(AT_ONCE_ALL)),
        }
    }
}

#[derive(Default)]
struct Cache {
    /// Each address's bytes, and the addresses oldest first
    pictures: HashMap<String, Arc<Vec<u8>>>,
    order: VecDeque<String>,
    bytes: usize,
}

impl Cache {
    fn get(&self, url: &str) -> Option<Arc<Vec<u8>>> {
        self.pictures.get(url).cloned()
    }

    fn put(&mut self, url: &str, bytes: Arc<Vec<u8>>) {
        if bytes.len() > MAX_CACHED || self.pictures.contains_key(url) {
            return;
        }
        self.bytes += bytes.len();
        self.pictures.insert(url.to_string(), bytes);
        self.order.push_back(url.to_string());
        while self.bytes > MAX_CACHED {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(gone) = self.pictures.remove(&oldest) {
                self.bytes -= gone.len();
            }
        }
    }
}

/// A transparent pixel: the answer for a picture on the internet that could not be fetched or drawn
fn nothing_picture() -> Arc<Picture> {
    static PICTURE: OnceLock<Arc<Picture>> = OnceLock::new();
    PICTURE
        .get_or_init(|| {
            let pixel = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 0]));
            let mut bytes = Vec::new();
            let _ = image::DynamicImage::ImageRgba8(pixel)
                .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png);
            Arc::new(Picture {
                mime: PreviewMime::Png,
                bytes,
                width: 1,
                height: 1,
            })
        })
        .clone()
}

/// A picture that could not be fetched: answered with nothing to see, and done
fn not_fetched(files: &Files, asks: &super::Asks, events: &EventSink, request: u64, number: usize) {
    for what in [What::Page(0, nothing_picture()), What::Done] {
        record(
            files,
            asks,
            events,
            Outcome {
                owner: request,
                attachment: number,
                what,
            },
        );
    }
}

impl Core {
    /// The UI tests' picture server (`--picture-server http://127.0.0.1:<port>`): the one place on this computer a
    /// message's pictures may come from. Refused for anything but a loopback address, on a port that is none of the
    /// web's (a web server of this computer stays out of reach whatever starts the app), and set once
    pub fn use_test_picture_server(&self, base: &str) -> bool {
        let loopback = ["http://127.0.0.1:", "http://localhost:"];
        let base = base.trim_end_matches('/');
        let Some((host, port)) = loopback.iter().find_map(|prefix| {
            let port = base.strip_prefix(prefix)?;
            Some((&prefix[7..prefix.len() - 1], port))
        }) else {
            return false;
        };
        let Ok(port) = port.parse::<u16>() else {
            return false;
        };
        if port == 0 || pe_net::address::picture_port(port) {
            return false;
        }
        let server = Endpoint {
            host: host.to_string(),
            port,
        };
        self.previews.remote.server.set(server).is_ok()
    }

    /// Fetches the pictures on the internet among `inline` (each with whether it may be kept) for `request`, then
    /// hands each to the render thread; in the background, never on the calling thread
    pub(super) fn fetch_remote(self: &Arc<Self>, request: u64, inline: Vec<(InlineFile, bool)>) {
        if inline.is_empty() {
            return;
        }
        let Ok(runtime) = self.runtime() else {
            return;
        };
        let core = Arc::downgrade(self);
        runtime.spawn(async move {
            // the system's proxy is read by running a program: off the async threads
            let proxy = tokio::task::spawn_blocking(Proxy::system).await.unwrap_or_default();
            let proxy = Arc::new(proxy);
            let at_once = Arc::new(tokio::sync::Semaphore::new(AT_ONCE));
            let spent = Arc::new(AtomicUsize::new(0));
            let mut fetches = tokio::task::JoinSet::new();
            for (index, (file, keep)) in inline.into_iter().enumerate() {
                let (core, proxy, at_once, spent) = (core.clone(), proxy.clone(), at_once.clone(), spent.clone());
                fetches.spawn(async move {
                    let Some(core) = core.upgrade() else {
                        return;
                    };
                    // past the view's count: shows nothing, asks nothing
                    if index >= MAX_PICTURES {
                        let previews = &core.previews;
                        not_fetched(
                            &previews.files,
                            &previews.asks,
                            &core.events,
                            request,
                            file.picture.number,
                        );
                        return;
                    }
                    let all = core.previews.remote.all.clone();
                    let _view = at_once.acquire().await;
                    let _all = all.acquire().await;
                    core.fetch_one(request, file, keep, &proxy, &spent).await;
                });
            }
            while fetches.join_next().await.is_some() {}
        });
    }

    /// Fetches one picture of `request` and hands it to the render thread, or answers it with nothing
    async fn fetch_one(&self, request: u64, file: InlineFile, keep: bool, proxy: &Proxy, spent: &AtomicUsize) {
        let number = file.picture.number;
        let Some(url) = file.picture.remote.as_deref() else {
            return;
        };
        let files = self.previews.files.clone();
        // the view ended meanwhile
        if !lock(&files).contains_key(&(request, number)) {
            return;
        }
        let cached = unpoisoned(&self.previews.remote.cache).get(url);
        let bytes = match cached {
            Some(bytes) => Some(bytes),
            None => {
                let fetched = fetch_picture(PictureRequest {
                    url,
                    timeout: PICTURE_TIME,
                    max_bytes: MAX_PICTURE,
                    proxy,
                    trust: &pe_net::Trust::Platform,
                    allowed: self.previews.remote.server.get(),
                })
                .await;
                let within =
                    |bytes: &Vec<u8>| spent.fetch_add(bytes.len(), Ordering::Relaxed) + bytes.len() <= MAX_VIEW;
                let bytes = fetched
                    .ok()
                    .filter(|bytes| !bytes.is_empty() && within(bytes))
                    .map(Arc::new);
                if let (Some(bytes), true) = (&bytes, keep) {
                    unpoisoned(&self.previews.remote.cache).put(url, bytes.clone());
                }
                bytes
            }
        };
        // the view ended while the picture came: nothing more of it
        if !lock(&files).contains_key(&(request, number)) {
            return;
        }
        let (Some(bytes), Some(previewer)) = (bytes, self.previews.previewer.get()) else {
            not_fetched(&files, &self.previews.asks, &self.events, request, number);
            return;
        };
        previewer.request(Request {
            owner: request,
            attachment: number,
            file: bytes,
            about: file.about,
            pages: 1,
            keep,
            asked: false,
            inline: true,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cache_drops_the_oldest_past_its_limit() {
        let mut cache = Cache::default();
        let picture = |size: usize| Arc::new(vec![0u8; size]);
        cache.put("a", picture(MAX_CACHED / 2));
        cache.put("b", picture(MAX_CACHED / 2));
        assert!(cache.get("a").is_some() && cache.get("b").is_some());
        cache.put("c", picture(1));
        assert!(cache.get("a").is_none());
        assert!(cache.get("b").is_some() && cache.get("c").is_some());
        assert_eq!(cache.bytes, MAX_CACHED / 2 + 1);
        // one larger than all of it is not kept
        cache.put("huge", picture(MAX_CACHED + 1));
        assert!(cache.get("huge").is_none());
    }
}
