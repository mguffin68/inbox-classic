//! Pictures on the internet (docs/omarchy-pictures-plan.md, part B): once allowed, the core fetches each from its
//! public address and answers the document's preview address with its own encode; an address on this computer or the
//! user's network is never asked, and is answered with nothing to see; the same picture is fetched once.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pe_html::INLINE_BASE;

use super::*;
use crate::list_load::tests::opened;

/// A PNG, 48 by 24, of one colour
fn png(colour: [u8; 3]) -> Vec<u8> {
    let picture = image::RgbImage::from_pixel(48, 24, image::Rgb(colour));
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgb8(picture)
        .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
        .unwrap();
    bytes
}

/// A picture server on this computer: `/logo.png` is a blue PNG, anything else is not found. The request lines it
/// saw are kept
fn server() -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let kept = seen.clone();
    std::thread::spawn(move || {
        for mut socket in listener.incoming().flatten() {
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") && socket.read(&mut byte).unwrap_or(0) == 1 {
                head.push(byte[0]);
            }
            let line = String::from_utf8_lossy(&head)
                .lines()
                .next()
                .unwrap_or_default()
                .to_string();
            let found = line.starts_with("GET /logo.png ");
            kept.lock().unwrap().push(line);
            let body = if found { png([20, 60, 220]) } else { Vec::new() };
            let status = if found { "200 OK" } else { "404 Not Found" };
            let _ = socket.write_all(format!("HTTP/1.0 {status}\r\nContent-Length: {}\r\n\r\n", body.len()).as_bytes());
            let _ = socket.write_all(&body);
        }
    });
    (port, seen)
}

fn message(port: u16) -> Vec<u8> {
    let html = format!(
        "<p>News</p><img src=\"http://127.0.0.1:{port}/logo.png\" alt=\"Logo\">\
         <img src=\"http://192.168.1.1/router.png\"><img src=\"http://127.0.0.1:{port}/gone.png\">\
         <div style=\"background:url(http://127.0.0.1:{port}/logo.png)\">again</div>"
    );
    format!("From: news@example.com\r\nSubject: News\r\nMIME-Version: 1.0\r\nContent-Type: text/html\r\n\r\n{html}\r\n")
        .into_bytes()
}

fn answered(core: &Core, events: &Receiver<Event>, ask: u64) -> Arc<Picture> {
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        match events.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(Event::PreviewAnswered { ask: done }) if done == ask => return core.preview_answer(ask).unwrap(),
            Ok(_) => {}
            Err(error) => panic!("ask {ask} not answered: {error}"),
        }
    }
}

fn picture(core: &Arc<Core>, events: &Receiver<Event>, token: &str, number: usize) -> Arc<Picture> {
    let ask = core
        .preview_ask(&format!("/pv/{token}-{number}-0"))
        .unwrap_or_else(|| panic!("no ask of {number}"));
    answered(core, events, ask)
}

fn pixel(picture: &Picture) -> [u8; 4] {
    image::load_from_memory(&picture.bytes)
        .unwrap()
        .to_rgba8()
        .get_pixel(0, 0)
        .0
}

#[test]
fn only_the_test_server_is_allowed_on_this_computer() {
    let dir = pe_testkit::TempDir::new("core-remote-server");
    let (core, _, _) = opened(&dir, 1);
    for refused in [
        "http://example.com:80",
        // the web's own ports on this computer stay out of reach
        "http://127.0.0.1:80",
        "http://127.0.0.1:8080",
        "http://localhost:443",
        "https://127.0.0.1:443",
        "http://192.168.1.1:80",
        "http://127.0.0.1:",
        "http://127.0.0.1:x",
    ] {
        assert!(!core.use_test_picture_server(refused), "{refused}");
    }
    assert!(core.use_test_picture_server("http://127.0.0.1:8123/"));
    // set once
    assert!(!core.use_test_picture_server("http://127.0.0.1:8124"));
}

#[test]
fn pictures_on_the_internet_are_fetched_by_the_core() {
    let dir = pe_testkit::TempDir::new("core-remote-pictures");
    let (core, inbox, events) = opened(&dir, 1);
    let (port, seen) = server();
    assert!(core.use_test_picture_server(&format!("http://127.0.0.1:{port}")));
    core.store().set_source(inbox, 1, &message(port)).unwrap();

    // not allowed: nothing routed, nothing asked
    let blocked = super::tests::settled(&core, &events, || core.message_view(inbox, 1, false).unwrap().unwrap());
    assert!(blocked.remote_images);
    assert!(!blocked.document.contains("/pv/"), "{}", blocked.document);
    if let Some(token) = &blocked.preview_token {
        core.previews_end(token);
    }

    let view = super::tests::settled(&core, &events, || core.message_view(inbox, 1, true).unwrap().unwrap());
    let token = view.preview_token.clone().unwrap();
    let document = &view.document;
    let n = |i: usize| INLINE_BASE + i;
    assert!(
        document.contains(&format!("src=\"/pv/{token}-{}-0\" alt=\"Logo\"", n(0))),
        "{document}"
    );
    assert!(
        document.contains(&format!("url('/pv/{token}-{}-0')", n(0))),
        "{document}"
    );
    assert!(
        !document.contains("127.0.0.1") && !document.contains("192.168"),
        "{document}"
    );
    assert!(!document.contains("http:"), "{document}");

    // the server's picture, drawn again by the core
    let logo = picture(&core, &events, &token, n(0));
    assert_eq!((logo.width, logo.height), (48, 24));
    assert_ne!(logo.bytes, png([20, 60, 220]));
    assert!(pixel(&logo)[2] > 180, "{:?}", pixel(&logo));
    // the user's network is never asked, a picture not found shows nothing
    for number in [n(1), n(2)] {
        let nothing = picture(&core, &events, &token, number);
        assert_eq!((nothing.width, nothing.height), (1, 1));
        assert_eq!(pixel(&nothing)[3], 0);
    }
    // the logo once, though the text shows it twice; the router never
    let mut lines = seen.lock().unwrap().clone();
    lines.sort();
    assert_eq!(lines, ["GET /gone.png HTTP/1.0", "GET /logo.png HTTP/1.0"]);
    core.previews_end(&token);
}
