//! The proxy the system names for the web, for the pictures of messages (docs/omarchy-pictures-plan.md, part B): the
//! web views used it while they fetched pictures themselves, so a computer that reaches the internet only through a
//! proxy keeps its pictures now that the core fetches them.
//!
//! Where it is read: Windows' Internet Options (the user's `Internet Settings` in the registry), the Mac's network
//! settings (`scutil --proxy`), and on Linux `https_proxy`/`http_proxy`/`all_proxy` with `no_proxy`, else GNOME's
//! settings (`gsettings`). An automatic configuration script (PAC) is not run: such a computer fetches directly. A
//! proxy that wants a password is not supported. The parsers are pure functions over the text the system gives;
//! [`Proxy::system`] reads it, at most once a minute.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A proxy's host and port
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub host: String,
    pub port: u16,
}

/// The proxies for plain and encrypted web addresses, and the hosts reached without one
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Proxy {
    pub http: Option<Endpoint>,
    pub https: Option<Endpoint>,
    /// Host names or their endings (`.example.com`, `*.example.com`), and `<local>` for names without a dot
    pub bypass: Vec<String>,
    /// A SOCKS proxy is set, which this client can not use: where no HTTP proxy serves an address, nothing is fetched
    /// (rather than give away the address the proxy hides)
    pub socks: bool,
}

impl Proxy {
    /// No proxy: every picture is fetched directly
    pub fn none() -> Proxy {
        Proxy::default()
    }

    /// The proxy for `host` over `https` or plain HTTP, None to go directly
    pub fn for_host(&self, host: &str, https: bool) -> Option<&Endpoint> {
        let endpoint = if https { self.https.as_ref() } else { self.http.as_ref() }?;
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let bypassed = self.bypass.iter().any(|rule| {
            let rule = rule.trim().trim_end_matches('.').to_ascii_lowercase();
            if rule.is_empty() {
                return false;
            }
            if rule == "<local>" {
                return !host.contains('.');
            }
            if rule == "*" {
                return true;
            }
            let rule = rule.trim_start_matches('*');
            match rule.strip_prefix('.') {
                Some(suffix) => host == suffix || host.ends_with(&format!(".{suffix}")),
                None => host == rule || host.ends_with(&format!(".{rule}")),
            }
        });
        (!bypassed).then_some(endpoint)
    }

    /// The system's proxy, read again at most once a minute
    pub fn system() -> Proxy {
        static READ: Mutex<Option<(Instant, Proxy)>> = Mutex::new(None);
        let mut read = READ.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((at, proxy)) = read.as_ref()
            && at.elapsed() < Duration::from_secs(60)
        {
            return proxy.clone();
        }
        let proxy = read_system();
        *read = Some((Instant::now(), proxy.clone()));
        proxy
    }
}

/// `host:port`, `http://host:port/` or `[v6]:port`, the port `default` when it names none; None for a proxy this
/// client can not use (HTTPS or SOCKS to the proxy itself)
pub fn parse_endpoint(text: &str, default: u16) -> Option<Endpoint> {
    let text = text.trim();
    let rest = match text.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") => rest,
        Some(_) => return None,
        None => text,
    };
    // credentials are not supported: a proxy that wants them refuses, as it would the web view's requests
    let rest = rest.rsplit_once('@').map_or(rest, |(_, host)| host);
    let authority = rest.split('/').next().unwrap_or_default();
    let (host, port) = if let Some(v6) = authority.strip_prefix('[') {
        let (host, after) = v6.split_once(']')?;
        let port = after.strip_prefix(':').map(str::parse).transpose().ok()?;
        (host.to_string(), port.unwrap_or(default))
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => (host.to_string(), port.parse().ok()?),
            None => (authority.to_string(), default),
        }
    };
    let valid = !host.is_empty() && host.bytes().all(|b| b.is_ascii_alphanumeric() || b"-.:_".contains(&b));
    (valid && port > 0).then_some(Endpoint { host, port })
}

/// The proxy of the environment (`https_proxy`, `http_proxy`, `all_proxy`, in either case, and `no_proxy`), as curl
/// and most Linux programs read it; `get` gives a variable's value
pub fn from_environment(get: &dyn Fn(&str) -> Option<String>) -> Option<Proxy> {
    let var = |name: &str| {
        get(name)
            .or_else(|| get(&name.to_ascii_uppercase()))
            .filter(|value| !value.trim().is_empty())
    };
    let all = var("all_proxy");
    let https = var("https_proxy").or_else(|| all.clone());
    let http = var("http_proxy").or(all);
    if https.is_none() && http.is_none() {
        return None;
    }
    let socks = [&https, &http].iter().any(|value| {
        value
            .as_deref()
            .is_some_and(|value| value.trim().to_ascii_lowercase().starts_with("socks"))
    });
    let bypass = var("no_proxy")
        .map(|list| list.split(',').map(|rule| rule.trim().to_string()).collect())
        .unwrap_or_default();
    Some(Proxy {
        http: http.and_then(|value| parse_endpoint(&value, 80)),
        https: https.and_then(|value| parse_endpoint(&value, 80)),
        bypass,
        socks,
    })
}

/// Windows' Internet Options: `ProxyEnable`, `ProxyServer` (`host:port` for all, or `http=h:p;https=h:p`) and
/// `ProxyOverride` (`;`-separated, `<local>` among them)
pub fn from_windows(enabled: bool, server: &str, overrides: &str) -> Proxy {
    if !enabled || server.trim().is_empty() {
        return Proxy::none();
    }
    let mut proxy = Proxy::none();
    if server.contains('=') {
        for part in server.split(';') {
            let Some((scheme, value)) = part.split_once('=') else {
                continue;
            };
            match scheme.trim().to_ascii_lowercase().as_str() {
                "http" => proxy.http = parse_endpoint(value, 80),
                "https" => proxy.https = parse_endpoint(value, 80),
                "socks" => proxy.socks = !value.trim().is_empty(),
                _ => {}
            }
        }
    } else {
        let endpoint = parse_endpoint(server, 80);
        proxy.http = endpoint.clone();
        proxy.https = endpoint;
    }
    proxy.bypass = overrides
        .split(';')
        .map(|rule| rule.trim().to_string())
        .filter(|rule| !rule.is_empty())
        .collect();
    proxy
}

/// The output of the Mac's `scutil --proxy`: `HTTPEnable`, `HTTPProxy`, `HTTPPort`, the same for `HTTPS`, and the
/// `ExceptionsList` array
pub fn from_scutil(output: &str) -> Proxy {
    let value = |key: &str| {
        output.lines().find_map(|line| {
            let (name, value) = line.split_once(" : ")?;
            (name.trim() == key).then(|| value.trim().to_string())
        })
    };
    let endpoint = |prefix: &str| {
        if value(&format!("{prefix}Enable")).as_deref() != Some("1") {
            return None;
        }
        let host = value(&format!("{prefix}Proxy"))?;
        let port = value(&format!("{prefix}Port"))
            .and_then(|port| port.parse().ok())
            .unwrap_or(80);
        parse_endpoint(&format!("{host}:{port}"), 80)
    };
    let mut bypass = Vec::new();
    let mut in_exceptions = false;
    for line in output.lines() {
        let line = line.trim();
        if line.starts_with("ExceptionsList") {
            in_exceptions = true;
        } else if in_exceptions && line == "}" {
            in_exceptions = false;
        } else if in_exceptions && let Some((_, rule)) = line.split_once(" : ") {
            bypass.push(rule.trim().to_string());
        }
    }
    if value("ExcludeSimpleHostnames").as_deref() == Some("1") {
        bypass.push("<local>".to_string());
    }
    Proxy {
        http: endpoint("HTTP"),
        https: endpoint("HTTPS"),
        bypass,
        socks: value("SOCKSEnable").as_deref() == Some("1"),
    }
}

/// GNOME's proxy settings, each `gsettings get` answer as it prints it: the `mode` (`'manual'` is the only one used),
/// the HTTP, HTTPS and SOCKS hosts and ports, and the `ignore-hosts` list
pub fn from_gnome(mode: &str, http: (&str, &str), https: (&str, &str), socks: (&str, &str), ignore: &str) -> Proxy {
    if unquote(mode) != "manual" {
        return Proxy::none();
    }
    let endpoint = |(host, port): (&str, &str)| {
        let host = unquote(host);
        let port: u16 = port.trim().trim_start_matches("uint32 ").parse().ok()?;
        (!host.is_empty() && port > 0).then(|| parse_endpoint(&format!("{host}:{port}"), 80))?
    };
    let bypass = ignore
        .trim()
        .trim_start_matches("@as ")
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(unquote)
        .filter(|rule| !rule.is_empty())
        .map(String::from)
        .collect();
    Proxy {
        http: endpoint(http),
        https: endpoint(https),
        bypass,
        socks: endpoint(socks).is_some(),
    }
}

fn unquote(text: &str) -> &str {
    text.trim().trim_matches('\'').trim_matches('"')
}

/// The output of a program run without a window, None when it could not run or failed
#[allow(dead_code)]
fn run(program: &str, args: &[&str]) -> Option<String> {
    let mut command = std::process::Command::new(program);
    command
        .args(args)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console window flashes over the app
        command.creation_flags(0x0800_0000);
    }
    let output = command.output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(windows)]
fn read_system() -> Proxy {
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";
    let value = |name: &str| {
        let output = run("reg.exe", &["query", key, "/v", name])?;
        // "    ProxyServer    REG_SZ    host:port"
        output.lines().find_map(|line| {
            let mut words = line.split_whitespace();
            (words.next()? == name).then(|| {
                words.next();
                words.collect::<Vec<_>>().join(" ")
            })
        })
    };
    let enabled = value("ProxyEnable").is_some_and(|value| value.trim() == "0x1");
    if !enabled {
        return Proxy::none();
    }
    from_windows(
        true,
        &value("ProxyServer").unwrap_or_default(),
        &value("ProxyOverride").unwrap_or_default(),
    )
}

#[cfg(target_os = "macos")]
fn read_system() -> Proxy {
    run("/usr/sbin/scutil", &["--proxy"]).map_or_else(Proxy::none, |output| from_scutil(&output))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn read_system() -> Proxy {
    if let Some(proxy) = from_environment(&|name| std::env::var(name).ok()) {
        return proxy;
    }
    let get = |schema: &str, key: &str| run("gsettings", &["get", schema, key]).unwrap_or_default();
    let mode = get("org.gnome.system.proxy", "mode");
    if unquote(&mode) != "manual" {
        return Proxy::none();
    }
    let (http_host, http_port) = (
        get("org.gnome.system.proxy.http", "host"),
        get("org.gnome.system.proxy.http", "port"),
    );
    let (https_host, https_port) = (
        get("org.gnome.system.proxy.https", "host"),
        get("org.gnome.system.proxy.https", "port"),
    );
    let (socks_host, socks_port) = (
        get("org.gnome.system.proxy.socks", "host"),
        get("org.gnome.system.proxy.socks", "port"),
    );
    let ignore = get("org.gnome.system.proxy", "ignore-hosts");
    from_gnome(
        &mode,
        (&http_host, &http_port),
        (&https_host, &https_port),
        (&socks_host, &socks_port),
        &ignore,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoint(host: &str, port: u16) -> Option<Endpoint> {
        Some(Endpoint {
            host: host.to_string(),
            port,
        })
    }

    #[test]
    fn endpoints() {
        assert_eq!(
            parse_endpoint("proxy.example.com:3128", 80),
            endpoint("proxy.example.com", 3128)
        );
        assert_eq!(parse_endpoint("http://proxy:8080/", 80), endpoint("proxy", 8080));
        assert_eq!(
            parse_endpoint("http://user:secret@proxy:8080", 80),
            endpoint("proxy", 8080)
        );
        assert_eq!(parse_endpoint("proxy", 80), endpoint("proxy", 80));
        assert_eq!(parse_endpoint("[fd00::1]:3128", 80), endpoint("fd00::1", 3128));
        assert_eq!(parse_endpoint("socks5://proxy:1080", 80), None);
        assert_eq!(parse_endpoint("https://proxy:443", 80), None);
        assert_eq!(parse_endpoint("proxy:notaport", 80), None);
        assert_eq!(parse_endpoint("", 80), None);
        assert_eq!(parse_endpoint("pro xy:80", 80), None);
    }

    #[test]
    fn the_environment() {
        let vars = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| pairs.iter().find(|(n, _)| *n == name).map(|(_, v)| v.to_string())
        };
        assert_eq!(from_environment(&vars(&[])), None);
        let proxy = from_environment(&vars(&[
            ("HTTPS_PROXY", "http://proxy:3128"),
            ("no_proxy", "localhost, .example.com,intra"),
        ]))
        .unwrap();
        assert_eq!(proxy.https, endpoint("proxy", 3128));
        assert_eq!(proxy.http, None);
        assert_eq!(proxy.bypass, ["localhost", ".example.com", "intra"]);
        let all = from_environment(&vars(&[("all_proxy", "proxy:8080")])).unwrap();
        assert_eq!(
            (all.http.clone(), all.https.clone()),
            (endpoint("proxy", 8080), endpoint("proxy", 8080))
        );
        // lowercase first, as curl reads them
        let both = from_environment(&vars(&[("https_proxy", "a:1"), ("HTTPS_PROXY", "b:2")])).unwrap();
        assert_eq!(both.https, endpoint("a", 1));
        assert!(!both.socks);
        // a SOCKS proxy is no proxy this client uses, and it is noted so nothing goes around it
        let socks = from_environment(&vars(&[("all_proxy", "socks5h://127.0.0.1:9050")])).unwrap();
        assert_eq!(
            (socks.http.clone(), socks.https.clone(), socks.socks),
            (None, None, true)
        );
    }

    #[test]
    fn windows() {
        assert_eq!(from_windows(false, "proxy:8080", ""), Proxy::none());
        let one = from_windows(true, "proxy:8080", "<local>;*.example.com");
        assert_eq!(
            (one.http.clone(), one.https.clone()),
            (endpoint("proxy", 8080), endpoint("proxy", 8080))
        );
        assert_eq!(one.bypass, ["<local>", "*.example.com"]);
        let split = from_windows(true, "http=web:80;https=secure:8443;ftp=f:21", "");
        assert_eq!(
            (split.http, split.https),
            (endpoint("web", 80), endpoint("secure", 8443))
        );
    }

    #[test]
    fn the_mac() {
        let output = "<dictionary> {\n  ExceptionsList : <array> {\n    0 : *.local\n    1 : 169.254/16\n    2 : example.org\n  }\n  ExcludeSimpleHostnames : 1\n  FTPPassive : 1\n  HTTPEnable : 1\n  HTTPPort : 3128\n  HTTPProxy : proxy.example.com\n  HTTPSEnable : 1\n  HTTPSPort : 3129\n  HTTPSProxy : proxy.example.com\n}\n";
        let proxy = from_scutil(output);
        assert_eq!(proxy.http, endpoint("proxy.example.com", 3128));
        assert_eq!(proxy.https, endpoint("proxy.example.com", 3129));
        assert_eq!(proxy.bypass, ["*.local", "169.254/16", "example.org", "<local>"]);
        let off = from_scutil("<dictionary> {\n  HTTPEnable : 0\n  HTTPSEnable : 0\n}\n");
        assert_eq!(off, Proxy::none());
        assert!(from_scutil("<dictionary> {\n  SOCKSEnable : 1\n  SOCKSProxy : tor\n  SOCKSPort : 9050\n}\n").socks);
    }

    #[test]
    fn gnome() {
        let proxy = from_gnome(
            "'manual'\n",
            ("'proxy.example.com'\n", "3128\n"),
            ("'proxy.example.com'\n", "3129\n"),
            ("''\n", "0\n"),
            "['localhost', '127.0.0.0/8', '*.example.org']\n",
        );
        assert_eq!(proxy.http, endpoint("proxy.example.com", 3128));
        assert_eq!(proxy.https, endpoint("proxy.example.com", 3129));
        assert_eq!(proxy.bypass, ["localhost", "127.0.0.0/8", "*.example.org"]);
        assert_eq!(
            from_gnome("'none'", ("'p'", "1"), ("'p'", "1"), ("''", "0"), "@as []"),
            Proxy::none()
        );
        assert_eq!(
            from_gnome("'auto'", ("'p'", "1"), ("'p'", "1"), ("''", "0"), "@as []"),
            Proxy::none()
        );
        // a host with port 0 is no proxy
        assert_eq!(
            from_gnome("'manual'", ("''", "0"), ("'p'", "0"), ("''", "0"), "@as []").https,
            None
        );
    }

    #[test]
    fn bypassed_hosts() {
        let proxy = Proxy {
            http: endpoint("proxy", 80),
            https: endpoint("proxy", 80),
            bypass: vec![
                "<local>".into(),
                ".example.com".into(),
                "*.example.org".into(),
                "exact.net".into(),
            ],
            socks: false,
        };
        assert!(proxy.for_host("images.cdn.net", true).is_some());
        assert!(proxy.for_host("intranet", true).is_none());
        assert!(proxy.for_host("example.com", true).is_none());
        assert!(proxy.for_host("a.example.com", true).is_none());
        assert!(proxy.for_host("a.example.org", false).is_none());
        assert!(proxy.for_host("exact.net", true).is_none());
        assert!(proxy.for_host("sub.exact.net", true).is_none());
        assert!(proxy.for_host("notexact.net", true).is_some());
        let only_https = Proxy {
            https: endpoint("proxy", 80),
            ..Proxy::none()
        };
        assert!(only_https.for_host("a.com", false).is_none());
        assert!(only_https.for_host("a.com", true).is_some());
    }
}
