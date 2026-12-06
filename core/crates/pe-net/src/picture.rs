//! Fetching a picture a message names on the internet (docs/omarchy-pictures-plan.md, part B). Only addresses of the
//! public internet are asked ([`crate::address`]): the name is checked before it is resolved, every address it
//! resolves to after (one private address among public ones refuses the name), and the connection is made to the
//! addresses that were checked, so a second answer of the name's DNS server can not point it elsewhere. Redirects are
//! followed here, at most [`MAX_REDIRECTS`], each one checked as the first address was.
//!
//! Through the system's proxy ([`crate::proxy`]) where it names one: the name is checked, and the addresses too when
//! this computer can resolve it; an encrypted address goes through a `CONNECT` tunnel, a plain one as a request for
//! the whole URL. The request carries no cookie and no Referer, and asks for pictures only.

use std::net::SocketAddr;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::address::{picture_port, public_ip, public_name};
use crate::http::{self, HttpError, Method, Url};
use crate::proxy::{Endpoint, Proxy};
use crate::{Stream, Trust, stream, tls};

/// The most redirects followed for one picture
pub const MAX_REDIRECTS: usize = 5;

/// The longest head of a proxy's answer to `CONNECT`
const MAX_CONNECT_HEAD: usize = 16 * 1024;

/// A picture to fetch
pub struct PictureRequest<'a> {
    /// `http://`, `https://` or protocol-relative (`//host/...`, fetched over https)
    pub url: &'a str,
    /// For the whole fetch, redirects and proxy included
    pub timeout: Duration,
    /// The largest picture taken
    pub max_bytes: usize,
    pub proxy: &'a Proxy,
    /// Certificates trusted for https: the platform's, or the tests' own
    pub trust: &'a Trust,
    /// The tests' picture server on this computer, allowed as it is (host and port as its URLs name them); None in
    /// the app
    pub allowed: Option<&'a Endpoint>,
}

#[derive(Debug)]
pub enum PictureError {
    /// An address on the user's own network, or a port pictures do not come from
    Refused,
    /// Not an http(s) address this client reads
    BadUrl,
    Net(crate::Error),
    TooLarge,
    /// The server answered with no picture
    Status(u16),
    TooManyRedirects,
    Malformed,
}

impl std::fmt::Display for PictureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PictureError::Refused => f.write_str("not an address on the internet"),
            PictureError::BadUrl => f.write_str("not a web address"),
            PictureError::Net(error) => write!(f, "{error}"),
            PictureError::TooLarge => f.write_str("the picture is too large"),
            PictureError::Status(status) => write!(f, "the server answered {status}"),
            PictureError::TooManyRedirects => f.write_str("too many redirects"),
            PictureError::Malformed => f.write_str("not an HTTP response"),
        }
    }
}

impl std::error::Error for PictureError {}

impl From<HttpError> for PictureError {
    fn from(error: HttpError) -> Self {
        match error {
            HttpError::Net(error) => PictureError::Net(error),
            HttpError::TooLarge => PictureError::TooLarge,
            HttpError::BadUrl | HttpError::BadRequest => PictureError::BadUrl,
            HttpError::Malformed => PictureError::Malformed,
        }
    }
}

/// The URL of a picture as this client reads it: a protocol-relative one over https; None for anything else
pub fn picture_url(url: &str) -> Option<Url> {
    let url = url.trim();
    if url.starts_with("//") {
        return http::parse_url_with(&format!("https:{url}"), true);
    }
    http::parse_url_with(url, true)
}

/// Where a redirect's `Location` points, read against the URL that answered with it
fn redirected(base: &Url, location: &str) -> Option<Url> {
    let location = location.trim();
    let lower = location.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return http::parse_url_with(location, true);
    }
    // another scheme (`ftp:`, `data:`): a colon before any slash, question mark or hash
    let scheme_end = location.find([':', '/', '?', '#']);
    if scheme_end.is_some_and(|at| location.as_bytes()[at] == b':') {
        return None;
    }
    if location.starts_with("//") {
        let scheme = if base.https { "https" } else { "http" };
        return http::parse_url_with(&format!("{scheme}:{location}"), true);
    }
    let path = if location.starts_with('/') {
        location.to_string()
    } else {
        // relative to the base's folder, its query left behind
        let base_path = base.path.split('?').next().unwrap_or("/");
        let folder = &base_path[..base_path.rfind('/').map_or(0, |at| at + 1)];
        format!("{}{location}", if folder.is_empty() { "/" } else { folder })
    };
    http::parse_url_with(&format!("{}{path}", base.origin()), true)
}

/// Fetches a picture: its bytes, as the server sent them (the caller decodes them)
pub async fn fetch_picture(request: PictureRequest<'_>) -> Result<Vec<u8>, PictureError> {
    let work = async {
        let mut url = picture_url(request.url).ok_or(PictureError::BadUrl)?;
        for _ in 0..=MAX_REDIRECTS {
            let response = fetch_once(&url, &request).await?;
            match response.status {
                200 => return Ok(response.body),
                301 | 302 | 303 | 307 | 308 => {
                    let location = response
                        .header("location")
                        .ok_or(PictureError::Status(response.status))?;
                    let next = redirected(&url, location).ok_or(PictureError::BadUrl)?;
                    // never from an encrypted address down to a plain one
                    if url.https && !next.https {
                        return Err(PictureError::Refused);
                    }
                    url = next;
                }
                status => return Err(PictureError::Status(status)),
            }
        }
        Err(PictureError::TooManyRedirects)
    };
    tokio::time::timeout(request.timeout, work)
        .await
        .map_err(|_| PictureError::Net(crate::Error::Timeout))?
}

/// Whether `url` is the tests' allowed picture server
fn allowed(url: &Url, request: &PictureRequest) -> bool {
    request
        .allowed
        .is_some_and(|endpoint| endpoint.host.eq_ignore_ascii_case(&url.host) && endpoint.port == url.port)
}

/// One request, no redirect followed
async fn fetch_once(url: &Url, request: &PictureRequest<'_>) -> Result<http::Response, PictureError> {
    let test_server = allowed(url, request);
    if !test_server && (!public_name(&url.host) || !picture_port(url.port)) {
        return Err(PictureError::Refused);
    }
    let headers = [("Accept", "image/*")];
    let max_response = request.max_bytes + 64 * 1024;
    let proxy = (!test_server)
        .then(|| request.proxy.for_host(&url.host, url.https))
        .flatten();
    // a SOCKS proxy this client can not use: nothing goes around it (whoever set one would not want their address
    // given away by a picture)
    if proxy.is_none() && !test_server && request.proxy.socks {
        return Err(PictureError::Refused);
    }
    let mut stream = match proxy {
        None => {
            let addresses = stream::resolve(&url.host, url.port)
                .await
                .map_err(|e| PictureError::Net(e.into()))?;
            if !test_server && !addresses.iter().all(|address| public_ip(address.ip())) {
                return Err(PictureError::Refused);
            }
            connect(addresses, url, request.trust).await?
        }
        Some(proxy) => {
            // where this computer can resolve the name, its addresses are judged too, and the proxy is sent to the
            // address judged (it never resolves the name to another); where only the proxy can, the name's checks
            // above are all there is, as for the web view before
            let checked = match stream::resolve(&url.host, url.port).await {
                Ok(addresses) if !addresses.iter().all(|address| public_ip(address.ip())) => {
                    return Err(PictureError::Refused);
                }
                Ok(addresses) => addresses.first().copied(),
                Err(_) => None,
            };
            through(proxy, url, checked, request.trust).await?
        }
    };
    let target = match (proxy, url.https) {
        // a plain request through a proxy names the whole URL
        (Some(_), false) => url.href(),
        _ => url.path.clone(),
    };
    let bytes = http::request_bytes_to(&target, url, Method::Get, &headers, b"");
    Ok(http::exchange(&mut stream, &bytes, max_response, Method::Get).await?)
}

/// A connection to the first of `addresses` that answers, with TLS for https
async fn connect(addresses: Vec<SocketAddr>, url: &Url, trust: &Trust) -> Result<Stream, PictureError> {
    let socket = stream::connect_first(addresses)
        .await
        .map_err(|e| PictureError::Net(e.into()))?;
    let _ = socket.set_nodelay(true);
    secure(socket, url, trust).await
}

/// `socket` with TLS for an https `url`, as it is for a plain one
async fn secure(socket: TcpStream, url: &Url, trust: &Trust) -> Result<Stream, PictureError> {
    if !url.https {
        return Ok(Stream::Plain(socket));
    }
    let tls = tls::handshake(socket, &url.host, trust)
        .await
        .map_err(|failure| PictureError::Net(failure.into()))?;
    Ok(Stream::Tls(Box::new(tls)))
}

/// A connection to `url` through `proxy`: a `CONNECT` tunnel for https (to the address `checked` when there is one,
/// the name kept for TLS), the proxy itself for plain http
async fn through(
    proxy: &Endpoint,
    url: &Url,
    checked: Option<SocketAddr>,
    trust: &Trust,
) -> Result<Stream, PictureError> {
    let addresses = stream::resolve(&proxy.host, proxy.port)
        .await
        .map_err(|e| PictureError::Net(e.into()))?;
    let mut socket = stream::connect_first(addresses)
        .await
        .map_err(|e| PictureError::Net(e.into()))?;
    let _ = socket.set_nodelay(true);
    if !url.https {
        return Ok(Stream::Plain(socket));
    }
    let authority = match checked {
        Some(address) => address.to_string(),
        None => format!("{}:{}", url.host, url.port),
    };
    let connect = format!("CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\nUser-Agent: InboxClassic\r\n\r\n");
    let io = |e: std::io::Error| PictureError::Net(crate::Error::Io(e));
    socket.write_all(connect.as_bytes()).await.map_err(io)?;
    // the proxy's answer, byte by byte up to its blank line: what follows is the server's TLS
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if socket.read(&mut byte).await.map_err(io)? == 0 || head.len() >= MAX_CONNECT_HEAD {
            return Err(PictureError::Malformed);
        }
        head.push(byte[0]);
    }
    let status = std::str::from_utf8(&head)
        .ok()
        .filter(|head| head.starts_with("HTTP/1."))
        .and_then(|head| head.split(' ').nth(1))
        .and_then(|status| status.parse::<u16>().ok())
        .ok_or(PictureError::Malformed)?;
    if !(200..300).contains(&status) {
        return Err(PictureError::Status(status));
    }
    secure(socket, url, trust).await
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::{Arc, Mutex};

    use tokio::net::TcpListener;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot really";

    /// A server on this computer that answers each connection with the response `answer` gives for its request
    /// head, and keeps the request heads it saw
    async fn server(answer: fn(&str, u16) -> Vec<u8>) -> (u16, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let kept = seen.clone();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let kept = kept.clone();
                tokio::spawn(async move {
                    let mut head = Vec::new();
                    let mut byte = [0u8; 1];
                    while !head.ends_with(b"\r\n\r\n") {
                        if socket.read(&mut byte).await.unwrap_or(0) == 0 {
                            return;
                        }
                        head.push(byte[0]);
                    }
                    let head = String::from_utf8_lossy(&head).into_owned();
                    let response = answer(&head, port);
                    kept.lock().unwrap().push(head);
                    let _ = socket.write_all(&response).await;
                    let _ = socket.shutdown().await;
                });
            }
        });
        (port, seen)
    }

    fn ok(_: &str, _: u16) -> Vec<u8> {
        let mut response = format!(
            "HTTP/1.0 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\n\r\n",
            PNG.len()
        )
        .into_bytes();
        response.extend_from_slice(PNG);
        response
    }

    fn request<'a>(url: &'a str, proxy: &'a Proxy, allowed: Option<&'a Endpoint>) -> PictureRequest<'a> {
        static TRUST: Trust = Trust::Platform;
        PictureRequest {
            url,
            timeout: Duration::from_secs(20),
            max_bytes: 1024 * 1024,
            proxy,
            trust: &TRUST,
            allowed,
        }
    }

    fn local(port: u16) -> Endpoint {
        Endpoint {
            host: "127.0.0.1".into(),
            port,
        }
    }

    #[tokio::test]
    async fn the_allowed_test_server_answers() {
        let (port, seen) = server(ok).await;
        let url = format!("http://127.0.0.1:{port}/logo.png?x=1");
        let allowed = local(port);
        let bytes = fetch_picture(request(&url, &Proxy::none(), Some(&allowed)))
            .await
            .unwrap();
        assert_eq!(bytes, PNG);
        let head = seen.lock().unwrap()[0].clone();
        assert!(head.starts_with("GET /logo.png?x=1 HTTP/1.0\r\n"), "{head}");
        assert!(head.contains("Accept: image/*\r\n"), "{head}");
        assert!(!head.to_ascii_lowercase().contains("cookie"), "{head}");
        assert!(!head.to_ascii_lowercase().contains("referer"), "{head}");
    }

    #[tokio::test]
    async fn this_computer_and_the_local_network_are_never_asked() {
        let (port, seen) = server(ok).await;
        for url in [
            format!("http://127.0.0.1:{port}/a.png"),
            format!("http://localhost:{port}/a.png"),
            "http://127.0.0.1/a.png".to_string(),
            "http://192.168.1.1/a.png".to_string(),
            "http://10.0.0.1:8080/a.png".to_string(),
            "http://169.254.169.254/latest/meta-data".to_string(),
            "http://printer.local/a.png".to_string(),
            "http://router/a.png".to_string(),
            "http://2130706433/a.png".to_string(),
            // a public name on a port pictures do not come from
            "http://example.com:25/a.png".to_string(),
        ] {
            let result = fetch_picture(request(&url, &Proxy::none(), None)).await;
            assert!(matches!(result, Err(PictureError::Refused)), "{url}: {result:?}");
        }
        // the allowance is for the one server: another port of this computer is still refused
        let other = local(port + 1);
        let result = fetch_picture(request(
            &format!("http://127.0.0.1:{port}/a.png"),
            &Proxy::none(),
            Some(&other),
        ))
        .await;
        assert!(matches!(result, Err(PictureError::Refused)), "{result:?}");
        assert!(seen.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_redirect_to_the_local_network_is_refused() {
        fn to_router(_: &str, _: u16) -> Vec<u8> {
            b"HTTP/1.0 302 Found\r\nLocation: http://192.168.1.1/admin\r\n\r\n".to_vec()
        }
        let (port, _) = server(to_router).await;
        let allowed = local(port);
        let url = format!("http://127.0.0.1:{port}/a.png");
        let result = fetch_picture(request(&url, &Proxy::none(), Some(&allowed))).await;
        assert!(matches!(result, Err(PictureError::Refused)), "{result:?}");
    }

    #[tokio::test]
    async fn redirects_are_followed_a_few_times() {
        fn moved(head: &str, port: u16) -> Vec<u8> {
            if head.starts_with("GET /final.png") {
                return ok(head, port);
            }
            let next = if head.starts_with("GET /first") {
                "/second"
            } else {
                "final.png"
            };
            format!("HTTP/1.0 301 Moved\r\nLocation: {next}\r\n\r\n").into_bytes()
        }
        let (port, seen) = server(moved).await;
        let allowed = local(port);
        let url = format!("http://127.0.0.1:{port}/first");
        assert_eq!(
            fetch_picture(request(&url, &Proxy::none(), Some(&allowed)))
                .await
                .unwrap(),
            PNG
        );
        assert_eq!(seen.lock().unwrap().len(), 3);

        fn forever(_: &str, _: u16) -> Vec<u8> {
            b"HTTP/1.0 302 Found\r\nLocation: /again\r\n\r\n".to_vec()
        }
        let (port, seen) = server(forever).await;
        let allowed = local(port);
        let url = format!("http://127.0.0.1:{port}/again");
        let result = fetch_picture(request(&url, &Proxy::none(), Some(&allowed))).await;
        assert!(matches!(result, Err(PictureError::TooManyRedirects)), "{result:?}");
        assert_eq!(seen.lock().unwrap().len(), MAX_REDIRECTS + 1);
    }

    #[tokio::test]
    async fn limits_and_answers_without_a_picture() {
        fn big(_: &str, _: u16) -> Vec<u8> {
            let mut response = b"HTTP/1.0 200 OK\r\n\r\n".to_vec();
            response.extend(std::iter::repeat_n(b'x', 2 * 1024 * 1024));
            response
        }
        let (port, _) = server(big).await;
        let allowed = local(port);
        let url = format!("http://127.0.0.1:{port}/big.png");
        let result = fetch_picture(request(&url, &Proxy::none(), Some(&allowed))).await;
        assert!(matches!(result, Err(PictureError::TooLarge)), "{result:?}");

        fn missing(_: &str, _: u16) -> Vec<u8> {
            b"HTTP/1.0 404 Not Found\r\nContent-Length: 0\r\n\r\n".to_vec()
        }
        let (port, _) = server(missing).await;
        let allowed = local(port);
        let url = format!("http://127.0.0.1:{port}/gone.png");
        let result = fetch_picture(request(&url, &Proxy::none(), Some(&allowed))).await;
        assert!(matches!(result, Err(PictureError::Status(404))), "{result:?}");
    }

    #[tokio::test]
    async fn a_plain_picture_through_the_proxy() {
        fn proxy_answer(head: &str, port: u16) -> Vec<u8> {
            assert!(
                head.starts_with("GET http://images.example.com/a.png HTTP/1.0\r\n"),
                "{head}"
            );
            ok(head, port)
        }
        let (port, seen) = server(proxy_answer).await;
        let proxy = Proxy {
            http: Some(local(port)),
            https: Some(local(port)),
            bypass: Vec::new(),
            socks: false,
        };
        let bytes = fetch_picture(request("http://images.example.com/a.png", &proxy, None))
            .await
            .unwrap();
        assert_eq!(bytes, PNG);
        assert!(seen.lock().unwrap()[0].contains("Host: images.example.com\r\n"));
        // the proxy is no way around the policy
        let result = fetch_picture(request("http://192.168.1.1/a.png", &proxy, None)).await;
        assert!(matches!(result, Err(PictureError::Refused)), "{result:?}");
        let result = fetch_picture(request("http://localhost/a.png", &proxy, None)).await;
        assert!(matches!(result, Err(PictureError::Refused)), "{result:?}");
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn an_encrypted_picture_through_the_proxy_asks_for_a_tunnel() {
        fn refuse_tunnel(_: &str, _: u16) -> Vec<u8> {
            b"HTTP/1.1 403 Forbidden\r\n\r\n".to_vec()
        }
        let (port, seen) = server(refuse_tunnel).await;
        let proxy = Proxy {
            https: Some(local(port)),
            ..Proxy::none()
        };
        let result = fetch_picture(request("https://images.example.com/a.png", &proxy, None)).await;
        assert!(matches!(result, Err(PictureError::Status(403))), "{result:?}");
        // to the address this computer resolved and judged, or to the name where it can not resolve it
        let head = seen.lock().unwrap()[0].clone();
        let first = head.lines().next().unwrap_or_default().to_string();
        assert!(
            first.starts_with("CONNECT ") && first.ends_with(":443 HTTP/1.1"),
            "{head}"
        );
        assert!(
            !first.contains("images.example.com") || head.contains("Host: images.example.com:443\r\n"),
            "{head}"
        );
    }

    #[tokio::test]
    async fn a_socks_proxy_is_not_gone_around() {
        let proxy = Proxy {
            socks: true,
            ..Proxy::none()
        };
        let result = fetch_picture(request("https://images.example.com/a.png", &proxy, None)).await;
        assert!(matches!(result, Err(PictureError::Refused)), "{result:?}");
    }

    #[test]
    fn redirect_locations() {
        let base = picture_url("https://cdn.example.com/a/b/pic.png?size=2").unwrap();
        let href = |location: &str| redirected(&base, location).map(|url| url.href());
        assert_eq!(
            href("https://other.example.com/x.png").as_deref(),
            Some("https://other.example.com/x.png")
        );
        assert_eq!(
            href("//img.example.com/y.png").as_deref(),
            Some("https://img.example.com/y.png")
        );
        assert_eq!(href("/root.png").as_deref(), Some("https://cdn.example.com/root.png"));
        assert_eq!(
            href("next.png").as_deref(),
            Some("https://cdn.example.com/a/b/next.png")
        );
        assert_eq!(href("ftp://example.com/x"), None);
        assert_eq!(
            picture_url("//cdn.example.com/p.png").map(|url| url.href()).as_deref(),
            Some("https://cdn.example.com/p.png")
        );
        assert!(picture_url("data:image/png;base64,AAAA").is_none());
        assert!(picture_url("javascript:alert(1)").is_none());
    }
}
